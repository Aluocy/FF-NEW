"""Local media service. Run with conda run -n ai_drama python media-worker/main.py."""
import json, os, re, subprocess, shutil, threading, sys
from pathlib import Path
from dataclasses import dataclass, field
ROOT=Path(__file__).resolve().parent.parent
DATA=Path(os.environ.get("AI_VIDEO_DATA", ROOT/"data")).resolve()
TOKEN=os.environ.get("MEDIA_TOKEN", "")
FFMPEG=os.environ.get("FFMPEG_PATH", "ffmpeg")
FFPROBE=os.environ.get("FFPROBE_PATH", "ffprobe")
slots=threading.BoundedSemaphore(2)
def run(args,cwd=None,timeout=900):
    result=subprocess.run(args,cwd=cwd,capture_output=True,timeout=timeout,creationflags=subprocess.CREATE_NO_WINDOW if os.name=="nt" else 0)
    if result.returncode: raise ValueError(result.stderr.decode("utf8",errors="replace")[-1600:])
    return result.stdout.decode("utf8",errors="replace")
def probe(file):
    p=json.loads(run([FFPROBE,"-v","error","-show_format","-show_streams","-of","json",str(file)],timeout=30))
    v=next((s for s in p.get("streams",[]) if s["codec_type"]=="video"),{})
    a=next((s for s in p.get("streams",[]) if s["codec_type"]=="audio"),{})
    return dict(duration=float(p.get("format",{}).get("duration",0) or 0),width=v.get("width",0),height=v.get("height",0),hasVideo=bool(v),hasAudio=bool(a),videoCodec=v.get("codec_name",""))
def source(name):
    if not name or Path(name).name!=name: raise ValueError("Invalid asset filename")
    p=(DATA/"files"/name).resolve()
    if p.parent!=(DATA/"files").resolve() or not p.is_file(): raise ValueError("Asset file missing")
    return p
@dataclass
class Task:
    jobId:str
    operation:str
    episode:dict=field(default_factory=dict)
    series:dict=field(default_factory=dict)
    assets:list=field(default_factory=list)
    quality:str="hd"
    allowSilent:bool=False

def stamp(seconds):
    ms=round(seconds*1000)
    return f"{ms//3600000:02}:{ms//60000%60:02}:{ms//1000%60:02},{ms%1000:03}"
def render(t,folder):
    shots=t.episode.get("shots",[])
    if not shots: raise ValueError("No shots")
    assets={a["id"]:a for a in t.assets}
    w,h={"draft":(360,640),"hd":(720,1280),"full":(1080,1920)}.get(t.quality,(720,1280))
    if t.series.get("format")=="16:9": w,h=h,w
    if t.series.get("format")=="1:1": h=w
    total=0.; cues=[]; sources=[]
    for i,s in enumerate(shots):
        visual=assets.get(s.get("videoAssetId") or s.get("imageAssetId"))
        if not visual: raise ValueError(f"镜头{i+1}没有采用画面")
        audio=assets.get(s.get("audioAssetId")); duration=float(s["duration"])
        if audio and float(audio.get("duration",0))>duration+.05: raise ValueError(f"镜头{i+1}配音超时，请同步时长")
        if audio and audio.get("sourceText") and audio["sourceText"]!=s.get("narration",""): raise ValueError("旁白更改后需重新配音")
        if not audio and s.get("narration","").strip() and not t.allowSilent: raise ValueError("存在未配音镜头")
        image=visual["mime"].startswith("image/")
        if not image and float(s.get("trimIn",0))>=float(visual.get("duration",0)): raise ValueError("裁切起点超出视频")
        args=[FFMPEG,"-y","-v","error"]+(["-loop","1"] if image else ["-ss",str(s.get("trimIn",0))])+["-i",str(source(visual["file"]))]
        args+=(["-i",str(source(audio["file"]))] if audio else ["-f","lavfi","-i","anullsrc=r=48000:cl=stereo"])
        vf=f"scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=24,tpad=stop_mode=clone:stop_duration={duration}"
        args += ["-map","0:v:0","-map","1:a:0","-vf",vf,"-af","apad","-t",str(duration),"-c:v","libx264","-preset","veryfast","-crf","22","-pix_fmt","yuv420p","-c:a","aac","-ar","48000","-ac","2","-threads","2",f"{i:03}.mp4"]
        run(args,folder)
        text=str(s.get("subtitle") or s.get("narration") or "").strip()
        sentences=[v.strip() for v in re.split(r"(?<=[。！？!?；;])",text) if v.strip()]
        chars=sum(map(len,sentences)); cursor=total
        spoken=min(float(audio.get("duration",duration)) if audio else duration,duration)
        for line in sentences:
            dt=spoken*len(line)/chars
            cues.append((cursor,cursor+dt,line));cursor+=dt
        sources.append(dict(shotId=s["id"],visualId=visual["id"],audioId=audio["id"] if audio else None,trimIn=s.get("trimIn",0),duration=duration))
        total+=duration
    composition=t.episode.get("composition",{})
    srt=composition.get("customSrt","").strip()
    if srt:
        entries=re.findall(r"(\d\d:\d\d:\d\d,\d{3})\s*-->\s*(\d\d:\d\d:\d\d,\d{3})",srt)
        def sec(s):
            h,m,v=s.split(":");return int(h)*3600+int(m)*60+float(v.replace(",","."))
        prev=0
        if not entries: raise ValueError("SRT格式无效")
        for start,end in entries:
            a,b=sec(start),sec(end)
            if a<prev or b<=a or b>total+.05: raise ValueError("SRT时间重叠或超出成片")
            prev=b
    else: srt="\n".join(f"{i+1}\n{stamp(a)} --> {stamp(b)}\n{text}\n" for i,(a,b,text) in enumerate(cues))
    (folder/"subtitles.srt").write_text(srt,encoding="utf8")
    (folder/"concat.txt").write_text("\n".join(f"file '{i:03}.mp4'" for i in range(len(shots))),encoding="utf8")
    args=[FFMPEG,"-y","-v","error","-f","concat","-safe","1","-i","concat.txt"]
    bgm=assets.get(composition.get("bgmAssetId"))
    if bgm:
        vol=float(composition.get("bgmVolume",.15))
        if not 0<=vol<=1: raise ValueError("音乐音量无效")
        args += ["-stream_loop","-1","-i",str(source(bgm["file"])),"-filter_complex",f"[1:a]volume={vol}[bg];[0:a][bg]amix=inputs=2:duration=first:normalize=0,alimiter=limit=0.95[a]","-map","0:v:0","-map","[a]"]
    else: args += ["-map","0:v:0","-map","0:a:0"]
    if composition.get("burnSubtitles",True) and srt:
        args += ["-vf","subtitles=subtitles.srt:force_style='FontName=Microsoft YaHei,FontSize=12,Outline=1,Shadow=0,MarginV=18'","-c:v","libx264","-preset","veryfast","-crf","22"]
    else: args += ["-c:v","copy"]
    args += ["-c:a","aac","-t",str(total),"-movflags","+faststart","-threads","2","final.mp4"]
    run(args,folder)
    info=probe(folder/"final.mp4")
    if abs(info["duration"]-total)>.15 or not info["hasVideo"] or not info["hasAudio"]: raise ValueError("成片验证失败")
    report=dict(version=2,episode=t.episode,series=t.series,sources=sources,output=info,notes=["原视频声音静音；短视频尾帧保持；字幕句内按文本长度分配，非ASR对齐"])
    (folder/"production.json").write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding="utf8")
    return dict(video="final.mp4",subtitle="subtitles.srt",report="production.json",duration=info["duration"])
def narrate(t,folder):
    voices=[]
    for i,s in enumerate(t.episode.get("shots",[])):
        text=s.get("narration","").strip()
        if not text: continue
        tf=folder/f"voice-{i}.txt"; out=folder/f"voice-{i}.wav"; tf.write_text(text,encoding="utf8")
        run(["powershell.exe","-NoProfile","-NonInteractive","-ExecutionPolicy","Bypass","-File",str(ROOT/"scripts/speak.ps1"),"-TextFile",str(tf),"-OutFile",str(out)],timeout=120)
        voices.append(dict(shotId=s["id"],file=out.name,sourceText=text,**probe(out)))
    if not voices: raise ValueError("没有旁白文本")
    return dict(voices=voices)
def demo(t,folder):
    lines=[("打烊后的来信","雨夜，小满在旧书店发现一封没有邮票的信。"),("写给明天的你","信封上写着，请在明天到来之前打开。"),("熟悉的笔迹","她认出，那是失踪三年的哥哥的笔迹。"),("灯忽然亮了","一直停电的阁楼，忽然亮起了一盏灯。"),("楼上的脚步","楼上传来脚步声，和一句轻轻的别回头。"),("迟到的约定","小满握紧信封，想起儿时那个未完成的约定。"),("空白的照片","信里只有一张照片，照片中的书店空无一人。"),("门外的人影","门铃响了，玻璃门上映出一个熟悉的身影。"),("明天的答案","他隔着雨幕说，明天的答案就在你手里。"),("故事才刚开始","小满推开店门，时钟停在十一点五十九。")]
    font=Path("C:/Windows/Fonts/msyh.ttc")
    if font.is_file(): shutil.copyfile(font,folder/"font.ttc")
    shots=[]
    for i,(title,text) in enumerate(lines):
        (folder/"card.txt").write_text(f"{i+1:02} / 10\n\n{title}\n\n链路演示 · 非AI素材",encoding="utf8")
        vf="drawbox=x=30:y=50:w=300:h=360:color=0x142d36:t=fill,drawbox=x=65:y=95:w=230:h=245:color=0xb99f67:t=5,drawtext=fontfile=font.ttc:textfile=card.txt:expansion=none:fontcolor=0xf4ead5:fontsize=19:x=34:y=450:line_spacing=4"
        name=f"demo-{i}.png"
        run([FFMPEG,"-y","-v","error","-f","lavfi","-i",f"color=c=0x{24+i*2:02x}3d45:s=360x640:r=24","-vf",vf,"-frames:v","1","-threads","1",name],folder)
        shots.append(dict(title=title,narration=text,subtitle=text,duration=6,visual="程序演示色卡，非AI生成",imagePrompt="雨夜旧书店",videoPrompt="缓慢推进",file=name))
    return dict(shots=shots)
def process(t):
    if not re.fullmatch(r"[a-zA-Z0-9-]{1,80}", t.jobId): raise ValueError("Invalid job ID")
    folder=(DATA/"jobs"/t.jobId).resolve()
    if folder.parent!=(DATA/"jobs").resolve(): raise ValueError("Invalid job folder")
    folder.mkdir(parents=True,exist_ok=True)
    with slots:
        if t.operation=="render": return render(t,folder)
        if t.operation=="narrate": return narrate(t,folder)
        if t.operation=="demo": return demo(t,folder)
        raise ValueError("Unknown operation")

if __name__=="__main__":
    if sys.argv[1:]==["--desktop-worker"]:
        try:
            result=process(Task(**json.load(sys.stdin)))
            sys.stdout.write(json.dumps(result,ensure_ascii=True))
        except Exception as error:
            sys.stderr.write(json.dumps(str(error),ensure_ascii=True))
            sys.exit(1)
    else:
        from fastapi import FastAPI, Header, HTTPException
        import uvicorn
        app=FastAPI(title="AI Drama Media Worker")
        @app.get("/health")
        def health(): return dict(ok=True,python=sys.version,environment=os.environ.get("CONDA_DEFAULT_ENV",""))
        @app.post("/process")
        def process_http(t:Task,x_media_token:str=Header(default="")):
            if not TOKEN or x_media_token!=TOKEN: raise HTTPException(403,"Media token required")
            try: return process(t)
            except Exception as e: raise HTTPException(400,str(e)) from e
        uvicorn.run(app,host="127.0.0.1",port=int(os.environ.get("MEDIA_PORT","4319")))
