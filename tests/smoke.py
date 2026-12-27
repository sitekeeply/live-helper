"""No real model, outbound inference or GPU. Exercises the real HTTP server, bridges and FFmpeg.
Run after cargo build: python tests/smoke.py . Requires numpy and soundfile in this Python.
"""
import json, math, os, pathlib, socket, subprocess, sys, tempfile, time, urllib.error, urllib.request, wave
from threading import Thread
from contextlib import contextmanager
from urllib.parse import quote
from pathlib import Path

PROJECT=Path(__file__).resolve().parents[1]
BIN=Path(os.environ.get("TTS_WB_TEST_BIN", PROJECT/"target"/"debug"/("tts-workbench.exe" if os.name=="nt" else "tts-workbench")))
def put(base,name,s=""):
    p=base/name;p.parent.mkdir(parents=True,exist_ok=True);p.write_text(s,encoding="utf-8");return p

def stub_engines(root):
    cosy=root/"cosy";gpt=root/"gpt";gpt.mkdir()
    put(cosy,"cosyvoice/cli/cosyvoice.py",'''
import os,time
class AutoModel:
    def __init__(self,model_dir): assert os.path.isdir(model_dir)
    def add_zero_shot_spk(self,*args): pass
    def inference_instruct2(self,text,ins,ref,**kwargs):
        if text.startswith("并发"):time.sleep(.45)
        if text.startswith("重启"):
            import pathlib
            mark=pathlib.Path(os.environ["TTS_WB_HOME"])/"crash-once"
            if not mark.exists():mark.touch();os._exit(3)
        if text.startswith("失效"):raise ValueError("test error")
        yield {"tts_speech": b"data"}
    sample_rate=16000
''')
    put(cosy,"torch.py","def cat(parts,dim): return b'data'")
    put(cosy,"torchaudio.py",'''
import wave
def save(out,chunks,sr):
    with wave.open(out,"wb") as f:
        f.setparams((1,2,sr,0,"NONE","NONE"));f.writeframes(b"\\0\\0"*3200)
''')
    (cosy/"pretrained_models"/"Fun-CosyVoice3-0.5B").mkdir(parents=True)
    put(gpt,"GPT_SoVITS/TTS_infer_pack/TTS.py",'''
import numpy as np
class TTS_Config:
    def __init__(self,x):pass
class TTS:
    def __init__(self,c):pass
    def init_vits_weights(self,p):pass
    def init_t2s_weights(self,p):pass
    def run(self,j):
        n=round(32000*.21*len(j["text"]))
        yield 32000,(3000*np.sin(np.arange(n)*.11)).astype(np.int16)
''')
    ref=root/"owned-reference.wav"
    with wave.open(str(ref),"wb") as f:
        f.setparams((1,2,16000,0,"NONE","NONE"));f.writeframes(b"\0\0"*4500)
    w=root/"trusted";w.mkdir()
    return dict(COSYVOICE_DIR=str(cosy),GPT_SOVITS_DIR=str(gpt),
        COSYVOICE_PYTHON=sys.executable,GPT_SOVITS_PYTHON=sys.executable,TTS_WB_COSY_REF=str(ref),
        TTS_WB_GPT_REF=str(ref),TTS_WB_GPT_REF_TEXT="声音示例",TTS_WB_WEIGHTS_DIR=str(w),
        GPT_T2S_WEIGHTS=str(put(w,"base.ckpt")),GPT_VITS_WEIGHTS=str(put(w,"base.pth")))

@contextmanager
def service_directory():
    # Windows completes job termination asynchronously. Keep cleanup strict but
    # allow time for the OS to release the workers' current-directory handles.
    tmp = tempfile.TemporaryDirectory()
    try:
        yield tmp.name
    finally:
        for attempt in range(51):
            try:
                tmp.cleanup()
                break
            except PermissionError as error:
                if getattr(error, "winerror", None) not in (5, 32) or attempt == 50:
                    raise
                time.sleep(.1)


def run_test(prepare_runtime=None):
    with service_directory() as td:
        root=Path(td);env=os.environ.copy();env.update(stub_engines(root));env["TTS_WB_HOME"]=td
        options = ["--lan"]
        if prepare_runtime is not None:
            # Use the release binaries and actual packaged dependencies, with tiny
            # deterministic inference fixtures instead of downloading model weights.
            runtime = root / "runtime"
            prepare_runtime(runtime)
            env.pop("COSYVOICE_PYTHON")
            env.pop("GPT_SOVITS_PYTHON")
            env.update(TTS_WB_INSTALL_ENGINES="0", TTS_WB_DEVICE="cpu", PATH=str(runtime / "bin"),
                       FFMPEG=str(runtime / "bin" / ("ffmpeg.exe" if os.name == "nt" else "ffmpeg")))
            options = ["--managed", "--host", "127.0.0.1"]
        env["TTS_WB_ALLOWED_HOST"]="voice.example.com, TTS.example.com"
        put(root/"trusted","other.ckpt");put(root/"trusted","other.pth")
        def start():
            with socket.socket() as sock:sock.bind(("127.0.0.1",0));port=sock.getsockname()[1]
            proc=subprocess.Popen([str(BIN),*options,"--port",str(port)],env=env,cwd=root,stdout=subprocess.DEVNULL)
            return proc,"http://127.0.0.1:"+str(port)
        p,base=start()
        def req(path,body=None,method=None,headers=None,code=200,raw=False):
            h=dict(headers or {});payload=body
            if isinstance(body,dict):payload=json.dumps(body,ensure_ascii=False).encode();h["Content-Type"]="application/json"
            q=urllib.request.Request(base+path,data=payload,headers=h,method=method)
            try:resp=urllib.request.urlopen(q,timeout=15)
            except urllib.error.HTTPError as ex:resp=ex
            with resp:
                data=resp.read();assert resp.status==code,(path,resp.status,data[:120])
                return data if raw else json.loads(data)
        def ready():
            for i in range(160):
                try:
                    s=req("/api/status")
                    if s["cosy"]=="就绪" and s["gpt"]=="就绪":return s
                except OSError:pass
                time.sleep(.10)
            raise AssertionError("worker warmup did not complete")
        try:
            s=ready();assert s["cached_refs"]>=5 and s["cosy_ready_s"] is not None and s["gpt_ready_s"] is not None
            assert req("/api/history")==[] and not list((root/"data"/"outputs").glob("*.wav"))
            assert "音色工作台".encode() in req("/",raw=True)
            assert b"Voice Workbench" in req("/i18n.js", raw=True)
            for host in ("voice.example.com", "tts.example.com:8443"):
                req("/api/status", headers={"Host": host})
            req("/api/status", headers={"Host": "other.tts.example.com"}, code=403)
            req("/api/settings", {}, headers={"Host":"tts.example.com","Origin":"https://voice.example.com"}, code=403)
            opts=req("/api/refs");assert all(td not in x["path"] for x in opts)
            assert req("/ref-audio?path=default-cosy",raw=True)[:4]==b"RIFF"
            up=req("/api/upload-ref",(root/"owned-reference.wav").read_bytes(),headers={"x-name":quote("参考上传")})
            assert up["path"].startswith("参考上传") and req("/ref-audio?path="+quote(up["path"]),raw=True).startswith(b"RIFF")
            req("/api/upload-ref",b"1"*1500,headers={"x-name":"invalid"},code=400)
            vs=req("/api/voices");voice=dict(vs[0],id="",name="试音",ref=up["path"])
            voice=req("/api/voices",voice);assert voice["id"];voice["speed"]=1.1;req("/api/voices",voice)
            for text,v in [("试听",voice),("参考示例",dict(vs[1],gpt_weights="other.ckpt",vits_weights="other.pth"))]:
                req("/api/voices",v);it=req("/api/generate",{"text":text,"voice_id":v["id"],"emotion":"认真"});assert it["voice"]==v["name"]
                assert it["voice_id"] == v["id"]
                assert req("/outputs/"+it["file"],raw=True,headers={"Range":"bytes=0-3"},code=206)==b"RIFF"
            req("/api/generate",{"text":"","voice_id":voice["id"]},code=400)
            req("/api/generate",{"text":"重启测试","voice_id":voice["id"]})
            req("/api/generate",{"text":"失效测试","voice_id":voice["id"]},code=503)
            background=[];t=Thread(target=lambda:background.append(req("/api/generate",{"text":"并发测试","voice_id":voice["id"]})));t.start()
            for _ in range(50):
                if req("/api/status")["busy"]:break
                time.sleep(.01)
            req("/api/generate",{"text":"冲突","voice_id":voice["id"]},code=409);t.join();assert background
            assert len(req("/api/history"))==4
            req("/api/settings",{"preload_gpt":False},headers={"Origin":"https://invalid.example"},code=403)
            req("/ref-audio?path="+quote(str(root/"owned-reference.wav")),code=404)
            req("/api/voices",dict(voice,gpt_weights="../other.ckpt"),code=400)
            req("/api/voices/"+voice["id"],method="DELETE");assert len(req("/api/voices"))==3
            req("/api/settings",{"preload_gpt":False})
            p.terminate();p.wait(timeout=15);p,base=start()
            for _ in range(60):
                try:s=req("/api/status");break
                except OSError:time.sleep(.1)
            assert s["settings"]["preload_gpt"] is False and len(req("/api/history"))==4
            assert not any(str(root) in json.dumps(req(e)) for e in ["/api/status","/api/voices","/api/refs","/api/history"])
            # Only indexed WAVs can be removed. A stale clear must not delete a new result.
            def snapshot():
                with urllib.request.urlopen(base+"/api/history",timeout=5) as response:
                    return json.load(response),response.headers["ETag"],int(response.headers["X-History-Total"])
            items,tag,total=snapshot()
            assert total==len(items)==4 and tag
            outputs=root/"data"/"outputs"
            unrelated=put(outputs,"unrelated.wav","keep")
            file=items[0]["file"]
            req("/api/history/"+file,method="DELETE",headers={"Origin":"https://invalid.example"},code=403)
            req("/api/history",method="DELETE",headers={"Origin":"https://invalid.example"},code=403)
            req("/api/history/unrelated.wav",method="DELETE",code=404)
            req("/api/history/..%2Foutside.wav",method="DELETE",code=400)
            assert snapshot()==(items,tag,total) and (outputs/file).exists()
            assert req("/api/history/"+file,method="DELETE")["deleted"]==1
            req("/outputs/"+file,code=404)
            req("/api/history/"+file,method="DELETE",code=404)
            assert not (outputs/file).exists() and req("/api/history")==items[1:]
            _,tag,_=snapshot()
            req("/api/generate",{"text":"新记录","voice_id":vs[0]["id"]})
            req("/api/history",method="DELETE",headers={"If-Match":tag},code=412)
            items,newtag,total=snapshot()
            assert total==4 and newtag!=tag and all((outputs/x["file"]).is_file() for x in items)
            (outputs/items[1]["file"]).unlink()
            assert req("/api/history",method="DELETE",headers={"If-Match":newtag})["deleted"]==total
            assert req("/api/history")==[] and json.loads((root/"data"/"history.json").read_bytes())==[]
            assert list(outputs.iterdir())==[unrelated] and unrelated.read_text()=="keep"
            assert req("/ref-audio?path="+quote(up["path"]),raw=True).startswith(b"RIFF")
            print("OK: warmup, model probe, cached prompts, both adapters, weight swap, CRUD, upload+FFmpeg, range playback, busy, retry, persistence, history deletion, path/origin boundaries")
        finally:
            p.terminate();p.wait(timeout=15)
if __name__=="__main__":run_test()
