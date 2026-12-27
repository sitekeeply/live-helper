"""Internal JSON-lines bridge to the two upstream Python inference runtimes.
All web requests, concurrency, model lifecycle and persistence are owned by Rust.
The process reads trusted, resolved paths only from its local controller.
"""
import json
import os
import sys
import time
from pathlib import Path

# Third-party libraries also print directly to fd 1. Reserve the original fd for replies.
wire = os.fdopen(os.dup(1), "w", encoding="utf-8", buffering=1)
os.dup2(2, 1)
sys.stdout = sys.stderr
sys.stdin.reconfigure(encoding="utf-8")

def reply(value):
    print(json.dumps(value, ensure_ascii=False, allow_nan=False), file=wire, flush=True)

def required(key):
    if not os.environ.get(key):
        raise ValueError("missing " + key)
    return Path(os.environ[key]).expanduser().resolve(strict=True)

def init_cosy():
    global cv, torch, torchaudio
    root = required("COSYVOICE_DIR")
    weights = (Path(os.environ["COSYVOICE_MODEL"]).resolve(strict=True)
               if os.environ.get("COSYVOICE_MODEL") else root / "pretrained_models" / "Fun-CosyVoice3-0.5B")
    if not weights.is_dir():
        raise ValueError("missing CosyVoice model")
    sys.path[:0] = [str(root), str(root / "third_party" / "Matcha-TTS")]
    os.chdir(root)
    import torch, torchaudio
    from cosyvoice.cli.cosyvoice import AutoModel
    if os.environ.get("TTS_WB_WETEXT_OFFLINE") == "1":
        # WeText calls ModelScope independently of HF_HUB_OFFLINE. Keep its
        # optional frontend on the local cache, including on isolated LANs.
        from functools import partial
        try:
            from wetext import wetext
        except ImportError:
            pass
        else:
            if hasattr(wetext, "snapshot_download"):
                wetext.snapshot_download = partial(wetext.snapshot_download, local_files_only=True)
    cv = AutoModel(model_dir=str(weights))

def init_gpt():
    global tts, cur, DEFAULT_T2S, DEFAULT_VITS, np, sf, re
    import numpy as np, soundfile as sf, re
    root = required("GPT_SOVITS_DIR")
    if not (root / "GPT_SoVITS").is_dir():
        root = root / "repo"
    DEFAULT_T2S = str(required("GPT_T2S_WEIGHTS"))
    DEFAULT_VITS = str(required("GPT_VITS_WEIGHTS"))
    sys.path[:0] = [str(root), str(root / "GPT_SoVITS")]
    os.chdir(root)
    from GPT_SoVITS.TTS_infer_pack.TTS import TTS, TTS_Config
    device = os.environ.get("TTS_WB_DEVICE", "cuda")
    if device == "auto":
        import torch
        device = "cuda" if torch.cuda.is_available() else "cpu"
    cfg = TTS_Config({"custom": {"device": device, "is_half": device.startswith("cuda"),
        "version": os.environ.get("GPT_SOVITS_VERSION","v2ProPlus"),
        "t2s_weights_path": DEFAULT_T2S, "vits_weights_path": DEFAULT_VITS,
        "cnhuhbert_base_path": "GPT_SoVITS/pretrained_models/chinese-hubert-base",
        "bert_base_path": "GPT_SoVITS/pretrained_models/chinese-roberta-wwm-ext-large"}})
    tts = TTS(cfg)
    cur = {"t2s": DEFAULT_T2S, "vits": DEFAULT_VITS}

cache = {}
def speaker(ref, instruct):
    st = os.stat(ref)
    key = (ref, st.st_mtime_ns, st.st_size, instruct)
    if key not in cache:
        tag = "wb_" + str(len(cache))
        cv.add_zero_shot_spk("You are a helpful assistant. " + instruct + "<|endofprompt|>", ref, tag)
        cache[key] = tag
    return cache[key]

def cosy_job(job):
    ins = job["instruct"]
    tag = speaker(job["ref"], ins)
    if job.get("cmd") != "cache":
        prompt = "You are a helpful assistant. " + ins + "<|endofprompt|>"
        chunks = [x["tts_speech"] for x in cv.inference_instruct2(job["text"], prompt,
            job["ref"], zero_shot_spk_id=tag, stream=False, speed=job.get("speed",1.0))]
        if not chunks:
            raise RuntimeError("no audio")
        torchaudio.save(job["out"], torch.cat(chunks, dim=1), cv.sample_rate)
    return {"ok": True, "cached_refs": len(cache)}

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
    if np.max(np.abs(audio)) > 1.5: audio = audio / 32768.0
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

def main():
    kind = sys.argv[1]
    ffmpeg = Path(os.environ.get("FFMPEG") or "ffmpeg")
    if ffmpeg.is_absolute():
        os.environ["PATH"] = str(ffmpeg.parent) + os.pathsep + os.environ.get("PATH", "")
    os.environ.setdefault("GRADIO_ANALYTICS_ENABLED", "False")
    try:
        (init_cosy if kind == "cosyvoice" else init_gpt)()
        reply({"loaded": True})
    except Exception:
        import traceback
        traceback.print_exc(file=sys.stderr)
        reply({"loaded": False})
        return 2
    for line in sys.stdin:
        try:
            job = json.loads(line)
            result = cosy_job(job) if kind == "cosyvoice" else run_job(job)
            if kind == "gpt-sovits":
                result.pop("out",None)
                result["weights"] = {"t2s": Path(cur["t2s"]).name if job.get("gpt_weights") else "默认", "vits": Path(cur["vits"]).name if job.get("vits_weights") else "默认"}
            reply(result)
        except Exception:
            import traceback
            traceback.print_exc(file=sys.stderr)
            reply({"ok": False})
    return 0

if __name__ == "__main__":
    raise SystemExit(main())
