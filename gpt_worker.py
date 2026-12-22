"""GPT-SoVITS 常驻 worker：模型只加载一次，stdin/stdout 一行一个 JSON job。
兼容旧用法：python gpt_worker.py job.json（单次执行后退出）。"""
import sys, os, json, re, time
import numpy as np, soundfile as sf

GPT_DIR = os.environ.get('GPT_SOVITS_DIR', '/opt/gpt-sovits')
sys.path.insert(0, f'{GPT_DIR}/repo'); sys.path.insert(0, f'{GPT_DIR}/repo/GPT_SoVITS')
os.chdir(f'{GPT_DIR}/repo')
from GPT_SoVITS.TTS_infer_pack.TTS import TTS, TTS_Config

DEFAULT_T2S = os.environ.get('GPT_T2S_WEIGHTS', '/opt/gpt-sovits/weights-v2/GPT_weights_v2ProPlus/jing-v2-e10.ckpt')
DEFAULT_VITS = os.environ.get('GPT_VITS_WEIGHTS', '/opt/gpt-sovits/weights-v2/SoVITS_weights_v2ProPlus/jing-v2_e8_s312.pth')

t0 = time.time()
cfg = TTS_Config({'custom': {'device': 'cuda', 'is_half': True, 'version': 'v2ProPlus',
  't2s_weights_path': DEFAULT_T2S, 'vits_weights_path': DEFAULT_VITS,
  'cnhuhbert_base_path': 'GPT_SoVITS/pretrained_models/chinese-hubert-base',
  'bert_base_path': 'GPT_SoVITS/pretrained_models/chinese-roberta-wwm-ext-large'}})
tts = TTS(cfg)
cur = {'t2s': DEFAULT_T2S, 'vits': DEFAULT_VITS}
LOAD_S = round(time.time() - t0, 1)

def segments(text):
    parts = [p for p in re.split(r'(?<=[。！？!?；;])', text) if p.strip()]
    segs, buf = [], ''
    for p in parts:
        buf += p
        if len(buf) >= 20: segs.append(buf); buf = ''
    if buf:
        if segs and len(buf) < 12: segs[-1] += buf
        else: segs.append(buf)
    return segs or [text]

def synth(job, seg, seed):
    gen = tts.run({'text': seg, 'text_lang': 'zh', 'ref_audio_path': job['ref'],
      'prompt_text': job.get('ref_text', ''), 'prompt_lang': 'zh', 'text_split_method': 'cut0',
      'batch_size': 1, 'speed_factor': job.get('speed', 1.0), 'seed': seed, 'parallel_infer': False,
      'repetition_penalty': job.get('repetition_penalty', 1.1), 'top_k': 5,
      'top_p': job.get('top_p', 1.0), 'temperature': job.get('temperature', 0.9)})
    parts = list(gen); sr = parts[0][0]
    audio = np.concatenate([p[1] for p in parts]).astype(np.float64)
    if audio.max() > 1.5: audio = audio / 32768.0
    return sr, audio

def run_job(job):
    switch_s = 0.0
    t2s = job.get('gpt_weights') or DEFAULT_T2S
    vits = job.get('vits_weights') or DEFAULT_VITS
    if t2s != cur['t2s'] or vits != cur['vits']:
        ts = time.time()
        if vits != cur['vits']: tts.init_vits_weights(vits); cur['vits'] = vits
        if t2s != cur['t2s']: tts.init_t2s_weights(t2s); cur['t2s'] = t2s
        switch_s = round(time.time() - ts, 1)
    out_parts, sr, tries = [], 32000, 0
    for seg in segments(job['text']):
        best = None
        for seed in range(42, 50):
            tries += 1
            sr, a = synth(job, seg, seed)
            dur = len(a) / sr; rms = 20 * np.log10(np.sqrt(np.mean(a ** 2)) + 1e-12)
            ok = 0.14 <= dur / max(len(seg), 1) <= 0.40 and rms > -32
            if best is None or rms > best[1]: best = (a, rms)
            if ok: best = (a, rms); break
        a = best[0]
        idx = np.where(np.abs(a) > 0.01)[0]
        if len(idx): a = a[idx[0]:idx[-1] + 1]
        rms = np.sqrt(np.mean(a ** 2)) + 1e-12
        a = np.clip(a * (10 ** (-20 / 20) / rms), -0.98, 0.98)
        out_parts += [a, np.zeros(int(sr * 0.18))]
    sf.write(job['out'], np.concatenate(out_parts[:-1]), sr)
    return {'ok': True, 'out': job['out'], 'switch_s': switch_s, 'tries': tries,
            'weights': dict(cur)}

if len(sys.argv) > 1:  # 旧单次模式
    job = json.load(open(sys.argv[1], encoding='utf-8'))
    print(json.dumps(run_job(job), ensure_ascii=False)); sys.exit(0)

print(json.dumps({'ready': True, 'load_s': LOAD_S, 'weights': cur}), flush=True)
for line in sys.stdin:
    line = line.strip()
    if not line: continue
    try:
        job = json.loads(line)
        if job.get('cmd') == 'ping':
            print(json.dumps({'ok': True, 'weights': cur}), flush=True); continue
        print(json.dumps(run_job(job), ensure_ascii=False), flush=True)
    except Exception as e:
        import traceback; traceback.print_exc(file=sys.stderr)
        print(json.dumps({'ok': False, 'error': str(e)}), flush=True)
