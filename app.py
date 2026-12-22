import os, sys, json, time, uuid, threading, subprocess, hashlib
from pathlib import Path
from fastapi import FastAPI, Request, HTTPException
from fastapi.responses import FileResponse
from fastapi.staticfiles import StaticFiles

BASE = Path(os.environ.get('TTS_WB_HOME', '/opt/tts-workbench'))
DATA = BASE / 'data'; REFS = DATA / 'refs'; OUTS = DATA / 'outputs'
for d in (DATA, REFS, OUTS): d.mkdir(parents=True, exist_ok=True)
VOICES_F = DATA / 'voices.json'; HIST_F = DATA / 'history.json'; SETTINGS_F = DATA / 'settings.json'
COSY_DIR = os.environ.get('COSYVOICE_DIR', '/opt/cosyvoice/CosyVoice')
GPT_PY = os.environ.get('GPT_SOVITS_PYTHON', '/opt/gpt-sovits/.venv/bin/python')
COSY_REF = os.environ.get('TTS_WB_COSY_REF', '/opt/cosyvoice/voice-jing/jing-ref.wav')
GPT_REF = os.environ.get('TTS_WB_GPT_REF', '/opt/gpt-sovits/dataset/jing/wavs/jing_30.wav')
PORT = int(os.environ.get('TTS_WB_PORT', '7860'))
STARTED = time.time()

PRESETS = [
 dict(id='opt1', name='优化1 · 老张助播', engine='cosyvoice', ref=COSY_REF,
      ref_text='', instruct='请用亲切有活力的语气说，语速适中。', speed=1.0,
      temperature=0.9, top_p=1.0, repetition_penalty=1.1, note='定版参数，通畅优先'),
 dict(id='gptv2', name='GPT微调 v2', engine='gpt-sovits', ref=GPT_REF,
      ref_text='这里要注意，密钥绝对不能写进代码里。', instruct='', speed=1.0,
      temperature=0.9, top_p=1.0, repetition_penalty=1.1, note='最像本人，适合离线配音'),
 dict(id='cosy-builtin', name='CosyVoice 自带音色', engine='cosyvoice', ref=f'{COSY_DIR}/asset/zero_shot_prompt.wav',
      ref_text='', instruct='请用亲切有活力的语气说，语速适中。', speed=1.0,
      temperature=0.9, top_p=1.0, repetition_penalty=1.1, note='通畅度上限参考'),
]
EMOTIONS = {
 '亲切': '请用亲切有活力的语气说，语速适中。',
 '开心': '请用兴奋活泼、亲切有活力的语气说，语速适中偏快。',
 '安慰': '请用温和安慰、亲切耐心的语气说，语速稍慢。',
 '认真': '请用认真、可信、条理清楚的语气说，语速适中。',
 '兴奋': '请用非常兴奋、充满感染力的语气说，语速稍快。',
}

def load_json(p, default):
    try: return json.loads(p.read_text('utf-8'))
    except Exception: return default
def save_json(p, obj): p.write_text(json.dumps(obj, ensure_ascii=False, indent=1), 'utf-8')
if not VOICES_F.exists(): save_json(VOICES_F, PRESETS)
if not HIST_F.exists(): save_json(HIST_F, [])
if not SETTINGS_F.exists(): save_json(SETTINGS_F, {'preload_cosy': True, 'preload_gpt': True})
def settings(): return {**{'preload_cosy': True, 'preload_gpt': True}, **load_json(SETTINGS_F, {})}

app = FastAPI(title='音色工作台')
gen_lock = threading.Lock()
state = {'cosy': '未加载', 'gpt': '未加载', 'busy': False,
         'cosy_ready_s': None, 'gpt_ready_s': None, 'cached_refs': 0, 'gpt_weights': None}

# ---------- CosyVoice 常驻 + 参考特征缓存 ----------
_cosy = None; _cosy_lock = threading.Lock(); _ref_cache = {}

def get_cosy():
    global _cosy
    with _cosy_lock:
        if _cosy is None:
            state['cosy'] = '加载中'
            os.chdir(COSY_DIR)
            for p in (f'{COSY_DIR}/third_party/Matcha-TTS', COSY_DIR):
                if p not in sys.path: sys.path.insert(0, p)
            from cosyvoice.cli.cosyvoice import AutoModel
            _cosy = AutoModel(model_dir='pretrained_models/Fun-CosyVoice3-0.5B')
            state['cosy'] = '就绪'
            state['cosy_ready_s'] = round(time.time() - STARTED, 1)
        return _cosy

def cosy_spk_id(cv, ref, instruct):
    """同一参考音频+同一情绪指令只提取一次特征，之后切换音色直接命中缓存。"""
    st = os.stat(ref)
    key = hashlib.md5(f'{ref}|{st.st_mtime}|{st.st_size}|{instruct}'.encode()).hexdigest()[:16]
    if key not in _ref_cache:
        ins = f"You are a helpful assistant. {instruct}<|endofprompt|>"
        cv.add_zero_shot_spk(ins, ref, key)
        _ref_cache[key] = (ref, instruct)
        state['cached_refs'] = len(_ref_cache)
    return key

# ---------- GPT-SoVITS 常驻 worker ----------
def _read_json_line(stream):
    while True:
        line = stream.readline()
        if not line: raise RuntimeError('GPT worker 无响应')
        line = line.strip()
        if line.startswith('{'):
            try: return json.loads(line)
            except Exception: continue

class GptWorker:
    def __init__(self):
        self.proc = None; self.lock = threading.Lock()
    def _start(self):
        state['gpt'] = '加载中'
        self.proc = subprocess.Popen([GPT_PY, str(BASE / 'gpt_worker.py')],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(DATA / 'gpt_worker.log', 'ab'),
            text=True, bufsize=1)
        info = _read_json_line(self.proc.stdout)
        assert info.get('ready'), f'GPT worker 启动异常: {info}'
        state['gpt'] = '就绪'; state['gpt_weights'] = info.get('weights')
        if state['gpt_ready_s'] is None:
            state['gpt_ready_s'] = round(time.time() - STARTED, 1)
    def ensure(self):
        if self.proc is None or self.proc.poll() is not None:
            self._start()
    def run(self, job):
        with self.lock:
            for attempt in (1, 2):  # worker 崩了自动重启重试一次，不影响主服务
                try:
                    self.ensure()
                    self.proc.stdin.write(json.dumps(job, ensure_ascii=False) + '\n')
                    self.proc.stdin.flush()
                    r = _read_json_line(self.proc.stdout)
                    if r.get('weights'): state['gpt_weights'] = r['weights']
                    return r
                except Exception:
                    try: self.proc.kill()
                    except Exception: pass
                    self.proc = None; state['gpt'] = '未加载'
                    if attempt == 2: raise

gpt = GptWorker()

def _warm():
    s = settings()
    if s['preload_cosy']:
        try:
            cv = get_cosy()
            # 预缓存所有 CosyVoice 音色的参考特征（默认情绪+全部情绪预设），切换零等待
            for v in load_json(VOICES_F, PRESETS):
                if v.get('engine') == 'cosyvoice' and v.get('ref') and os.path.exists(v['ref']):
                    for ins in {v.get('instruct') or EMOTIONS['亲切'], *EMOTIONS.values()}:
                        try: cosy_spk_id(cv, v['ref'], ins)
                        except Exception: pass
        except Exception as e: state['cosy'] = f'加载失败: {e}'
    if s['preload_gpt']:
        try:
            with gpt.lock:
                gpt.ensure()
                warm = OUTS / '.warm.wav'
                gpt.proc.stdin.write(json.dumps(
                    {'text': '你好，模型预热。', 'ref': GPT_REF,
                     'ref_text': '这里要注意，密钥绝对不能写进代码里。', 'out': str(warm)},
                    ensure_ascii=False) + '\n'); gpt.proc.stdin.flush()
                _read_json_line(gpt.proc.stdout); warm.unlink(missing_ok=True)
        except Exception as e: state['gpt'] = f'加载失败: {e}'

threading.Thread(target=_warm, daemon=True).start()

@app.get('/api/status')
def status():
    return {**state, 'emotions': list(EMOTIONS), 'settings': settings(),
            'uptime_s': round(time.time() - STARTED)}

@app.post('/api/settings')
async def save_settings(req: Request):
    s = {**settings(), **await req.json()}
    save_json(SETTINGS_F, s)
    if s['preload_cosy'] and state['cosy'] == '未加载' or s['preload_gpt'] and state['gpt'] == '未加载':
        threading.Thread(target=_warm, daemon=True).start()
    return s

@app.get('/api/voices')
def voices(): return load_json(VOICES_F, PRESETS)

@app.post('/api/voices')
async def save_voice(req: Request):
    v = await req.json()
    if not v.get('name'): raise HTTPException(400, '名字不能为空')
    vs = load_json(VOICES_F, PRESETS)
    if not v.get('id'): v['id'] = uuid.uuid4().hex[:8]
    vs = [x for x in vs if x['id'] != v['id']] + [v]
    save_json(VOICES_F, vs); return v

@app.delete('/api/voices/{vid}')
def del_voice(vid: str):
    vs = [x for x in load_json(VOICES_F, PRESETS) if x['id'] != vid]
    save_json(VOICES_F, vs); return {'ok': True}

@app.get('/api/refs')
def refs():
    out = [{'name': '老张参考 (jing-ref)', 'path': COSY_REF},
           {'name': 'CosyVoice 自带', 'path': f'{COSY_DIR}/asset/zero_shot_prompt.wav'},
           {'name': 'GPT 参考 jing_30', 'path': GPT_REF}]
    for f in sorted(REFS.glob('*.wav')): out.append({'name': f.stem, 'path': str(f)})
    return out

@app.post('/api/upload-ref')
async def upload_ref(req: Request):
    name = req.headers.get('x-name', 'ref')
    safe = ''.join(c for c in name if c.isalnum() or c in '-_') or 'ref'
    raw = await req.body()
    if len(raw) < 1000: raise HTTPException(400, '音频太短')
    tmp = REFS / f'{safe}-{uuid.uuid4().hex[:6]}.src'; tmp.write_bytes(raw)
    dst = REFS / f'{safe}-{uuid.uuid4().hex[:6]}.wav'
    r = subprocess.run(['ffmpeg', '-y', '-i', str(tmp), '-ac', '1', '-ar', '16000', str(dst)],
                       capture_output=True, text=True, timeout=60)
    tmp.unlink(missing_ok=True)
    if r.returncode != 0: raise HTTPException(400, '音频转码失败，换个文件试试')
    return {'path': str(dst), 'name': dst.stem}

@app.get('/api/history')
def history(): return load_json(HIST_F, [])[:50]

@app.post('/api/generate')
def generate(body: dict):
    text = (body.get('text') or '').strip()
    if not text: raise HTTPException(400, '先输入文字')
    if len(text) > 1000: raise HTTPException(400, '一次最多 1000 字')
    vs = {v['id']: v for v in load_json(VOICES_F, PRESETS)}
    v = vs.get(body.get('voice_id'))
    if not v: raise HTTPException(400, '音色不存在')
    if not gen_lock.acquire(blocking=False):
        raise HTTPException(409, '正在生成上一条，稍等一下')
    state['busy'] = True
    t0 = time.time(); fname = f"{time.strftime('%Y%m%d-%H%M%S')}-{uuid.uuid4().hex[:6]}.wav"
    out = OUTS / fname; extra = {}
    try:
        if v['engine'] == 'cosyvoice':
            instruct = EMOTIONS.get(body.get('emotion'), v.get('instruct') or EMOTIONS['亲切'])
            cv = get_cosy()
            import torch, torchaudio
            spk = cosy_spk_id(cv, v['ref'], instruct)
            ins = f"You are a helpful assistant. {instruct}<|endofprompt|>"
            chunks = [j['tts_speech'] for j in cv.inference_instruct2(
                text, ins, v['ref'], zero_shot_spk_id=spk, stream=False,
                speed=float(v.get('speed') or 1.0))]
            torchaudio.save(str(out), torch.cat(chunks, dim=1), cv.sample_rate)
        else:
            job = {'text': text, 'ref': v['ref'], 'ref_text': v.get('ref_text', ''),
                   'temperature': float(v.get('temperature', 0.9)), 'top_p': float(v.get('top_p', 1.0)),
                   'repetition_penalty': float(v.get('repetition_penalty', 1.1)),
                   'speed': float(v.get('speed', 1.0)), 'out': str(out),
                   'gpt_weights': v.get('gpt_weights') or None,
                   'vits_weights': v.get('vits_weights') or None}
            r = gpt.run(job)
            if not r.get('ok') or not out.exists():
                raise HTTPException(500, 'GPT 生成失败: ' + str(r.get('error', ''))[-300:])
            extra = {'switch_s': r.get('switch_s', 0)}
    finally:
        state['busy'] = False; gen_lock.release()
    gen_s = round(time.time() - t0, 1)
    hist = load_json(HIST_F, [])
    item = {'file': fname, 'text': text, 'voice': v['name'], 'emotion': body.get('emotion', ''),
            'time': time.strftime('%m-%d %H:%M'), 'gen_s': gen_s, **extra}
    save_json(HIST_F, [item] + hist)
    return item

@app.get('/outputs/{fname}')
def output(fname: str):
    p = OUTS / Path(fname).name
    if not p.exists(): raise HTTPException(404, '文件不存在')
    return FileResponse(p, media_type='audio/wav')

@app.get('/ref-audio')
def ref_audio(path: str):
    p = Path(path)
    if not p.exists() or p.suffix.lower() != '.wav': raise HTTPException(404, '参考音频不存在')
    return FileResponse(p, media_type='audio/wav')

app.mount('/', StaticFiles(directory=str(BASE / 'static'), html=True), name='static')

if __name__ == '__main__':
    import uvicorn
    uvicorn.run(app, host='0.0.0.0', port=PORT, log_level='info')
