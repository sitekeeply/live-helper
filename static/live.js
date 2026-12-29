// Keep the live controls isolated from the workbench's existing styles and IDs.
(() => {
const host = document.getElementById('live')
const root = host.attachShadow({mode:'open'})
function previewMarkup(prefix,name){
 const first=prefix==='stream'
 return `<div id="${prefix}Preview" class="video-preview" data-state="loading" role="group" aria-label="OBS ${name}预览">
<video id="${prefix}Video" muted playsinline disablepictureinpicture disableremoteplayback preload="none" aria-label="${name}直播预览" hidden></video>
<span class="video-label">${name}</span>
<div id="${prefix}Notice" class="video-notice" role="status">正在读取视频流状态…</div>
<button type="button" id="${prefix}Open" class="video-open" hidden><i data-i="screen"></i>开启 OBS ${name}流</button>
<button type="button" id="${prefix}Toggle" class="video-control video-toggle" aria-label="暂停预览" hidden></button>
<div id="${prefix}Sound" class="video-sound" hidden>
<button type="button" id="${prefix}Mute" class="video-control video-mute" aria-label="开启预览声音" aria-controls="${prefix}Video"></button>
<input type="range" min="0" max="100" step="1" id="${prefix}Volume" class="video-volume" aria-label="${name}预览音量" value="100">
</div>
<button type="button" id="${first?'expand':'portraitExpand'}" class="video-control video-expand" aria-expanded="false" aria-controls="${prefix}Video" aria-label="页内放大" title="页内放大" hidden><i data-i="expand"></i></button>
${first?'<div id="petMessage" role="status"></div><div id="petLoad" hidden><span role="status"></span><button type="button" id="petRetry" hidden>重试</button></div>':''}
</div>`
}
root.innerHTML = `<style>
*{box-sizing:border-box}
:host{display:block;--ink:#24233a;--muted:#66697e;--line:#e7e7f1;--purple:#6844e7;--soft:#f2efff;
 margin:0;background:white;color:var(--ink);font:14px/1.5 system-ui,"PingFang SC","Microsoft YaHei",sans-serif}
button,input,select,textarea{font:inherit;color:inherit;border:1px solid #dddfea;background:white;border-radius:7px;padding:6px 10px;min-width:0}
select{appearance:none;cursor:pointer;text-overflow:ellipsis;padding-right:32px!important;background-image:url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20' fill='none' stroke='%2365697d' stroke-linecap='round' stroke-linejoin='round' stroke-width='1.8'%3E%3Cpath d='m5 8 5 5 5-5'/%3E%3C/svg%3E");background-position:right 8px center;background-size:18px 18px;background-repeat:no-repeat}
select:disabled{cursor:default}
@media(forced-colors:active){select{appearance:auto;background-image:none;padding-right:8px!important}}
#settingsError{position:fixed;left:50%;top:12px;transform:translateX(-50%);max-width:90vw;padding:8px 14px;border:1px solid #edd8c1;background:#fff9f1;color:#873908;border-radius:7px;z-index:20}
#settingsError:empty{display:none}
button{cursor:pointer;display:inline-flex;gap:7px;align-items:center;justify-content:center;font-weight:550;white-space:nowrap}
button:hover{background:var(--soft);color:var(--purple)}
button:disabled{opacity:.5;cursor:default}
:focus-visible{outline:3px solid #a58fff;outline-offset:2px}
svg{width:18px;height:18px;flex:none;vertical-align:middle;fill:none;stroke:currentColor;stroke-width:1.8;stroke-linecap:round;stroke-linejoin:round}
.console{position:relative;height:100%;display:flex;flex-direction:column;--pad:16px}
.row,h2{display:flex;align-items:center;gap:8px}
.bare{border:0;background:transparent;color:var(--muted);padding:5px}
.end{margin-left:auto}
.muted,small,time{color:var(--muted);font-size:13px}
.tag{border-radius:5px;font-size:12px;font-weight:550;color:var(--purple);background:var(--soft)}
h2,p{margin:0}
h2{font-size:16px;white-space:nowrap}
h2 svg,#roomForm label svg{color:var(--purple);width:19px;height:19px}
.controls{flex:none;padding:9px var(--pad);border-bottom:1px solid var(--line);max-height:40dvh;overflow:auto;overscroll-behavior:contain}
.title{justify-content:space-between;gap:12px}
.title,.roomControls,.tools{min-width:0}
.roomControls{flex:1;gap:13px;align-items:center}
#live{font-size:14px;font-weight:600}
#audience{display:inline-flex;align-items:center;gap:6px;font-size:14px;color:#53566d;font-variant-numeric:tabular-nums;white-space:nowrap}
#audience svg{width:17px;height:17px;color:var(--muted)}
.persona-settings{gap:12px;min-width:0}
.persona-settings>.setting{min-width:0;flex:1;gap:6px}
#visionOpen{flex:0 0 auto;width:auto;position:relative}
#visionOpen .arrow{display:none}
#visionOpen.setting{padding-inline-end:10px}
@media(max-width:1200px){.persona-settings{gap:8px}.persona-settings>.setting{gap:4px}}
#visionOpen[data-on] svg:first-child,#visionInObs[data-on]{color:#107e60}
#visionOpen[data-on]:after{content:"";position:absolute;right:0;top:calc(50% - 3px);width:6px;height:6px;background:#19ad82;border-radius:50%}
#visionInObs{font-size:13px;padding:5px 9px;color:var(--purple)}
#visionDialog{width:min(486px,94vw);max-height:94dvh}
#visionForm{font-size:13px;min-width:0}
#visionForm h2{gap:8px}
#visionForm label{margin:12px 0 0;min-width:0}
#visionForm .vision-power{margin:16px 0 0;border-top:1px solid var(--line);padding-top:14px}
#visionForm .vision-power label,#visionForm fieldset label{margin:0}
#visionForm .vision-power label{font-size:14px;font-weight:600;cursor:pointer}
#visionScope,#visionAddressNote,#visionCounts{font-size:12px;color:var(--muted);line-height:1.6;overflow-wrap:anywhere}
#visionScope,#visionAddressNote{margin:5px 0 0}
#visionForm select{width:100%;min-width:0;text-overflow:ellipsis}
#visionForm footer button{flex-shrink:0}
#visionCounts{min-width:0}
@media(max-height:780px){
 #visionForm label,#visionForm fieldset,#visionForm .vision-power,#visionForm footer{margin-top:9px}
 #visionForm .vision-power,#visionForm footer{padding-top:8px}
}
#visionForm .vision-grid{display:grid;grid-template-columns:minmax(0,1.25fr) minmax(0,1fr);gap:14px}
#visionForm input[type=text],#visionPeer{font:13px/1.6 ui-monospace,monospace}
#visionPeer{background:#f7f8fc;flex:1;margin:0}
#visionPeerRow .row{margin-top:6px}
#visionForm fieldset{border:0;border-top:1px solid var(--line);padding:8px 0 0;margin:16px 0 0}
#visionForm legend{padding:0 10px 0 0;font-weight:600}
#visionForm fieldset .row{gap:22px;flex-wrap:wrap}
#visionForm fieldset label,#visionForm label.row{display:flex;align-items:center;gap:7px;cursor:pointer}
#visionForm input[type=checkbox]:not(.room-switch){width:15px;height:15px;margin:0;accent-color:var(--purple)}
#visionError:not(:empty){margin-top:10px;color:#a33542}
#visionForm footer{margin-top:16px;border-top:1px solid var(--line);padding-top:12px}
#roomDialog{width:min(428px,94vw)}
#roomOptions{margin-top:15px;border-block:1px solid var(--line);padding:4px 0}
#roomOptions .row{min-height:44px;gap:10px}
#roomOptions .row+.row{border-top:1px solid #f1f1f6}
#roomOptions .row label{margin:0;cursor:pointer;flex:1}
#roomOptions small{font-size:12px;max-width:52%;text-align:right;text-overflow:ellipsis;overflow:hidden;white-space:nowrap}
#roomOptions .row .seconds{display:flex;align-items:center;gap:6px;color:var(--muted);font-weight:400;flex:none}
#roomOptions #roomCheckSeconds{height:29px;width:78px;padding:3px 5px 3px 8px;margin:0;text-align:right;font-variant-numeric:tabular-nums}
#roomOptions .room-switch{height:22px}
#roomOptions .room-switch:disabled{cursor:not-allowed}
#roomSaveError{margin-top:8px;color:#a33542;font-size:13px}
#roomSaveError:empty{display:none}
#roomDialog header,#roomDialog footer{display:flex;gap:10px;align-items:center;justify-content:space-between}
#roomDialog header{margin-bottom:16px}
#roomDialog label{margin:0 0 7px;font-size:13px}
#roomDialog footer{margin-top:18px}
#roomDialog #liveStatus{flex:1}
#roomDetail{margin-top:10px;font-size:13px;overflow-wrap:anywhere;color:var(--muted)}
#roomDetail:empty{display:none}
#roomDetail[data-error]{color:#a33542}
.tools,.toolbar{flex:none}
.tools{gap:12px}
.toolbar button,#roomForm input,#check{height:35px}
.toolbar button{padding:5px 13px}
.toolbar button:not(.primary) svg{color:var(--purple)}
.state{display:inline-flex;gap:7px;align-items:center;color:#686b80;font-size:13px}
.state:before{content:"";width:7px;height:7px;background:#9a9eb0;border-radius:50%}
.good{color:#107e60}
.good:before{background:#19bd8b}
.primary{background:var(--purple);color:white;border:0;padding:7px 16px;font-size:14px}
.primary:hover{background:#5632ce;color:white}
.stop,.stop:hover{background:#c13955}
#roomForm{margin:0;min-width:0}
#roomForm label{font-weight:600;white-space:nowrap}
#room{flex:1;letter-spacing:.4px;width:100%;margin:0}
#check{color:var(--purple);background:var(--soft);border-color:transparent}
#check:hover{background:#e7e1ff}
#live{white-space:nowrap;flex:none}
#live[data-error]{color:#a33542}
#live[data-error]:before{background:#ce5462}
#live[title]{cursor:help}
.grid{display:grid;grid-template-columns:minmax(0,1fr) clamp(288px,24%,392px);grid-template-rows:minmax(0,1fr);flex:1;min-height:0}
.left,.log,.preview{display:flex;flex-direction:column;min-width:0;min-height:0}
.log,.preview{padding:10px var(--pad)}
.log{flex:1;overflow:auto;overscroll-behavior:contain}
.log>.row{flex-wrap:wrap;flex:none}
#eventDialog{width:min(1440px,96vw);padding:0;border:0;max-height:94dvh}
#eventDialog .log{border:0;box-shadow:none;height:90dvh}
#expandEvents{font-size:13px;gap:5px;color:var(--purple)}
#expandEvents svg{width:16px;height:16px}
.filters{display:flex;background:#f4f5f9;padding:3px;border-radius:9px}
.filters button{padding:4px 12px;font-size:13px;color:var(--muted);background:none;border:0;border-radius:7px}
.filters [aria-pressed=true]{background:white;color:var(--purple);box-shadow:0 1px 5px #24233a12}
.empty{text-align:center;color:var(--muted);padding:24px 8px}
#events{margin-top:8px;flex:1;min-height:60px;overflow:auto;overscroll-behavior:contain;overflow-anchor:none;scrollbar-gutter:stable}
#petSpeech{display:flex;align-items:center;gap:9px;flex:none;min-width:0;margin-top:10px;padding-top:10px;border-top:1px solid var(--line)}
#petSpeechText{flex:1;min-width:0;height:36px;padding:6px 11px;font-size:14px}
#petSpeechText::placeholder{color:#828197}
#petSpeech button{height:36px;min-width:84px;padding:6px 13px;font-size:14px}
#petSpeech [hidden],#petSpeechStatus:empty{display:none}
#petSpeechStatus{color:var(--muted);font-size:12px;overflow:hidden;max-width:43%;text-overflow:ellipsis;white-space:nowrap}
#petSpeechStatus.error{color:#af3048}
#petSpeechStop{color:#ac2947;border-color:#efbfcc;background:#fff6f8}
#events table{width:100%;table-layout:fixed;border-spacing:0;text-align:left}
#events th{position:sticky;top:0;z-index:1;background:#f6f6fb;color:#64677d;font-size:13px;font-weight:550;padding:6px 8px}
#events th:first-child{width:86px;border-radius:6px 0 0 6px}
#events th:nth-child(2){width:64px}
/* Fixed-layout tables split the remaining columns equally for a mixed
   length/percentage clamp. Keep the message column as the only auto width. */
#events th:nth-child(3){width:22%}
#events th:last-child{border-radius:0 6px 6px 0}
.event td{overflow-wrap:anywhere;vertical-align:top;padding:5px 8px;border-bottom:1px solid #f0f0f6}
.event:last-child td{border-bottom:0}
time{font-variant-numeric:tabular-nums}
.event .tag{display:inline-block;text-align:center;padding:1px 6px}
.chat{background:#edf4ff;color:#3166bb}
.join{background:#e7faf4;color:#14795f}
.gift{background:#fff0e5;color:#aa4618}
.message .inline-icon{display:inline-block;width:1.5em;height:1.5em;vertical-align:middle;object-fit:contain;margin-inline:1px}
.message .inline-icon:only-child{width:1.85em;height:1.85em}
.event b{font-weight:550}
.event .visitor-link{display:inline;padding:0;color:inherit;background:none;border:0;white-space:normal;text-align:start;overflow-wrap:anywhere;line-height:inherit;min-height:0}
.event .visitor-link:hover,.event .visitor-link:focus-visible{color:var(--purple);text-decoration:underline;text-underline-offset:3px}
.event .visitor-link small{font-size:12px;margin-left:5px;font-weight:500;color:var(--purple)}
.event .visitor-link small.ignored{color:#946232}
.event .message{white-space:pre-wrap;unicode-bidi:plaintext}
.event .missing{color:var(--muted)}
.empty button{display:block;margin:10px auto 0;color:var(--purple);padding:5px 12px}
.preview{border-left:1px solid var(--line);overflow:auto;overscroll-behavior:contain}
.preview>.row,.actions,.setting{flex:none}
#streamPreviews{display:flex;flex-direction:column;gap:7px;flex:0 1 auto;min-height:120px;max-height:clamp(160px,calc(100dvh - 490px),450px);margin:8px 0}
.video-preview{position:relative;flex:1 1 198px;display:grid;place-items:center;isolation:isolate;overflow:hidden;border-radius:8px;background:#161721;color:white;width:100%;min-height:54px;max-height:222px}
.video-preview:is([data-state=off],[data-state=unsupported]){flex:0 1 72px}
.video-preview .video-label{position:absolute;bottom:7px;right:8px;background:#121324ab;color:white;font-size:12px;line-height:20px;padding:0 6px;border-radius:4px;pointer-events:none}
.video-preview[data-state=off] .video-label{display:none}
.video-preview.expanded{position:absolute;inset:0;aspect-ratio:auto;margin:0;max-height:none;height:100%;border-radius:0;z-index:12;background:#101116}
.video-preview[data-state=off],.video-preview[data-state=unsupported]{background:#f5f5fb;color:var(--muted);box-shadow:inset 0 0 0 1px var(--line)}
.video-preview video{position:absolute;inset:0;width:100%;height:100%;object-fit:contain;pointer-events:none}
.video-preview .video-control{position:absolute;top:8px;color:white;background:#121324a6;border:1px solid #ffffff38;border-radius:6px;padding:5px;z-index:1;line-height:1}
.video-preview .video-control:hover{background:#151526e0}
.video-preview .video-control svg{width:17px;height:17px}
.video-preview .video-control:focus-visible{outline-color:white;outline-offset:1px}
.video-expand{right:8px}
.video-toggle{left:8px}
.video-sound{position:absolute;left:43px;top:8px;display:flex;align-items:center;z-index:1;max-width:calc(100% - 88px);border-radius:6px;background:#121324a6}
.video-preview .video-mute{position:static;background:none}
.video-preview .video-mute:hover{background:#151526a6}
.video-volume{width:0;min-width:0;height:29px;margin:0;opacity:0;accent-color:white;cursor:pointer;padding:0;border:0}
.video-sound:is(:hover,:focus-within) .video-volume,.video-preview.expanded .video-volume{width:78px;opacity:1;margin:0 9px 0 6px}
.video-sound[data-blocked] .video-mute::after{content:"开声音";font-size:12px}
@media(max-width:735px){.video-preview:not(.expanded) .video-sound{left:8px;top:auto;bottom:8px;max-width:calc(100% - 16px)}
.video-preview:not(.expanded) .video-sound[data-blocked] .video-mute::after{content:none}}
.video-notice{position:relative;grid-area:1/1;line-height:1.5;font-size:13px;text-align:center;padding:4px 10px;border-radius:6px;color:inherit;overflow-wrap:anywhere}
.video-preview:not([data-state=off],[data-state=unsupported]) .video-notice{background:#101119b8}
.video-preview[data-state=off] .video-notice{align-self:end;font-size:12px;color:#a33542}
.video-open{grid-area:1/1;color:var(--purple);background:#fff;border-color:#dcd6f5;white-space:nowrap;font-size:13px;padding:7px 12px;gap:7px}
.video-open:hover{background:var(--soft);border-color:#beaffb}
.video-open svg{width:16px;height:16px}
.video-preview #petMessage{z-index:2;top:auto;left:8px;bottom:8px;max-width:calc(100% - 16px);max-height:60%}
#pet{width:100%;height:100%;overflow:visible}
.actions{display:flex;gap:9px}
.actions button{flex:1;font-size:13px;padding:6px 5px}
.actions button[aria-pressed=true]{border-color:#baabff;color:var(--purple);background:var(--soft)}
.setting{width:100%;padding:10px 0;border:0;border-top:1px solid var(--line);border-radius:0;justify-content:flex-start;gap:10px}
.actions + .setting{margin-top:10px}
.voice-setting{display:flex;align-items:center;font-weight:550;white-space:nowrap}
#assistantVoice{margin-left:auto;width:64%;font-weight:400;padding:5px 8px;text-overflow:ellipsis}
#assistantVoice:enabled:hover{border-color:var(--purple)}
.voice-setting{padding-bottom:5px}
.setting svg{color:var(--muted)}
.setting .end{font-weight:400;color:#64677d}
dialog{width:min(450px,94vw);color:inherit;padding:20px;border:1px solid var(--line);border-radius:12px;max-height:92dvh;overflow:auto;overscroll-behavior:contain}
dialog::backdrop{background:#19143255}
dialog p,dialog label{display:block;margin:16px 0}
dialog input,dialog textarea,dialog select{width:100%;margin-top:6px}
[hidden]{display:none!important}
.setting .end{overflow:hidden;text-overflow:ellipsis}.setting .arrow{margin-left:0}
@media(prefers-reduced-motion:reduce){#pet *{animation:none!important}.wave #wave{transform:rotate(25deg)}}
@media(min-width:1900px){
 #events th:nth-child(3){width:260px}
}
@media(max-width:1000px){
 .console{--pad:12px}
 .grid{grid-template-columns:minmax(0,1fr) 290px}
 .title,.roomControls,.tools,.toolbar{gap:7px}
 #check,.toolbar button{padding-inline:8px}
 .filters button{padding-inline:8px}
 .preview h2+small svg,.actions svg,.voice-setting svg{display:none}
 .actions{gap:6px}
 #events th,.event td{padding-inline:5px}
 #events th:first-child{width:74px}
 #events th:nth-child(2){width:52px}
 #events th:nth-child(3){width:21%}
}
@media(max-width:880px){
 .title{flex-direction:column;align-items:stretch}
 .tools,.roomControls{justify-content:space-between}
 #roomForm{max-width:none}
 .toolbar{margin-left:auto}
 .grid{grid-template-columns:minmax(0,1fr) 265px}
 .preview h2+small{font-size:12px}
 .log>.row{gap:6px}
}
@media(max-width:735px){
 .console{--pad:10px}
 .grid{grid-template-columns:minmax(0,1fr);grid-template-rows:minmax(0,1fr) min(180px,32dvh)}
 .preview{display:grid;grid-template-columns:minmax(84px,1fr) minmax(0,1.65fr);grid-template-rows:auto auto auto auto;align-content:start;column-gap:10px;border-left:0;border-top:1px solid var(--line)}
 #streamPreviews{grid-column:1;grid-row:1/span 7;margin:0;min-height:135px;max-height:none;height:min(240px,40dvh)}
 .video-open{font-size:12px;padding:6px;white-space:normal}
 .video-open svg,.video-label{display:none}
 .preview>.row,.preview>.setting,.actions{grid-column:2;min-width:0}
 .actions{margin-top:6px}
 .actions+.setting{margin-top:6px}
 .setting{padding:6px 0;gap:5px}
 #assistantVoice{width:60%}
 #roomForm{gap:5px}
 .log,.preview{padding-block:7px}
}
@media(max-width:540px){
 .toolbar button,#roomForm input,#check{height:32px}
 .toolbar button,#check{font-size:13px;gap:4px;padding-inline:6px}
 #roomForm label svg,#check svg,.toolbar button svg,.preview h2+small,.setting svg,.log h2 svg{display:none}
 #roomForm label,.state,.setting,#room{font-size:13px}
 #room{padding-inline:5px}
 .state{gap:4px}
 .filters button{padding:4px 6px}
 .row h2{font-size:14px}
 #expandEvents{padding-inline:0}
 #events th,.event td{padding-inline:3px;font-size:13px}
 #events th:first-child{width:64px}
 #events th:nth-child(2){width:46px}
 .event .tag{padding-inline:4px}
}
@media(max-width:380px){
 .title .tools{flex-wrap:wrap}
 .tools .bare{padding:2px}
 .toolbar{gap:4px}
 .toolbar button{padding-inline:4px}
 .console{--pad:6px}
 .actions{gap:2px}
 .actions button{padding-inline:2px}
 #assistantVoice{width:54%}
}
@media(max-height:490px) and (max-width:735px){
 .grid{grid-template-rows:minmax(0,1fr) 24dvh}
}
#assistantBar{display:grid;grid-template-columns:minmax(0,1fr) auto;align-items:center;gap:6px;flex:none;min-width:0;margin:2px 0 0;grid-column:2}
#assistantBar:has(#liveChoices:not([hidden])) .state{grid-column:1;grid-row:2}
#assistantBar .state{min-width:0;overflow:hidden;white-space:nowrap;font-size:12px}
#assistantBar .state span{overflow:hidden;text-overflow:ellipsis}
#assistantBar #liveChoices{grid-column:1/-1;grid-row:1;gap:5px;justify-content:space-between;padding:3px 0}
#assistantBar #liveChoices label{font-size:12px;gap:3px;white-space:nowrap}
#assistantBar #assistantToggle{grid-column:2;justify-self:end;min-height:32px}
@media(min-width:736px){
 .preview .actions{flex:1 1 0;min-height:32px;max-height:none;align-content:start;grid-auto-rows:max-content;scrollbar-gutter:auto}
}
@media(max-height:575px) and (min-width:736px){#streamPreviews{max-height:26dvh}}

#assistantBar .state:before{flex:none}
#assistantBar button{font-size:13px;padding:4px 11px}
#assistantBar .error{color:#af3048}
.feedback-choices{display:flex;gap:12px;align-items:center;flex:none;font-size:13px}
.feedback-choices label,#assistantConfirm .feedback-choices label{display:inline-flex;align-items:center;gap:5px;margin:0;font-size:13px;cursor:pointer}
.feedback-choices input[type=checkbox]{width:15px;height:15px;margin:0;accent-color:var(--purple);cursor:pointer}
.feedback-choices label:has(input:disabled){color:var(--muted);cursor:default}
#assistantConfirm .feedback-choices{gap:20px;padding:12px 0 4px;margin-top:8px;border-top:1px solid var(--line)}
#assistantBar .state{line-height:1.4}

#assistantTab[data-active]:after{content:"";display:block;width:6px;height:6px;border-radius:50%;background:#1baf81}
.event.feedback b{font-weight:600;color:#6740ba}
.event.feedback .tag{background:#f1edff;color:#643bbe}
.event.feedback .speak{background:#fff1dd;color:#985100}
.event.feedback .bubble{background:#fcebf3;color:#a03f76}
.event.feedback .walk{background:#e5f5f8;color:#086778}
#panel[data-role-editor]{width:min(536px,94vw)}
#panel[data-role-editor] textarea{display:block;resize:vertical;line-height:1.65;min-height:110px;height:clamp(130px,35vh,252px)}
#settings footer{justify-content:flex-end}
#roleDefault{margin-right:auto}
#assistantConfirm{width:min(494px,94vw)}
#assistantConfirm h2{font-size:17px}
#assistantConfirm input[type=checkbox]{accent-color:var(--purple);width:16px;height:16px}
#assistantConfirm .obs-choice{margin:10px 0 4px}
.toolbar :is([data-open=model],[data-open=obs]){position:relative}
.toolbar [data-open]:after{content:"";position:absolute;width:6px;height:6px;background:#a3a6b5;border-radius:50%;right:4px;top:4px}
.toolbar [data-open][data-online]:after{background:#1a996e}
#panel[data-obs]{width:min(1050px,96vw);padding:18px 20px 14px;max-height:96dvh}
#panel[data-obs] footer{margin-top:12px;display:flex;justify-content:flex-end;flex-wrap:wrap}
#panel[data-obs] #fields{min-width:0}
.obsAddress,#obsHeading{display:flex;align-items:center;gap:9px}
#obsViews{display:flex;align-items:center;gap:8px;flex-wrap:wrap;margin-top:12px}
#obsViews button{font-size:14px;padding:5px 13px;gap:7px;color:var(--muted)}
#obsViews button::before{content:"";display:block;width:17px;height:11px;border-radius:2px;border:1.5px solid currentColor}
#obsViews button[data-view=portrait]::before{height:16px;width:10px}
#obsViews button[aria-pressed=true]{border-color:#c5b7fb;color:var(--purple);background:var(--soft);font-weight:600}
#obsViews button[data-state]::after{content:"";width:7px;height:7px;background:#a9a3b4;border-radius:50%}
#obsViews button[data-state=running]::after{background:#1a996e}
#obsViews button:is([data-state=starting],[data-state=failed])::after{background:#b56124}
#obsViews .obs-name{display:flex;align-items:center;gap:8px;font-size:13px;margin:0 0 0 auto;white-space:nowrap}
#obsViews .obs-name input{width:clamp(112px,16vw,200px);margin:0;font:13px ui-monospace,monospace;padding:7px 9px}
#obsViews .obs-name input:invalid{border-color:#ce5864}
#obsBar{display:grid;grid-template-columns:auto minmax(0,1fr) minmax(150px,auto);align-items:center;gap:6px 14px;margin:9px 0 12px}
#obsBar .obsAddress{grid-column:2;min-width:0}
#obsBar [hidden]{display:none}
#obsBar .obsAddress label{flex:0 0 30px;font-size:13px;font-weight:600}
#obsBar .obsAddress button{flex:none;padding:7px 12px}
#obsPower{display:flex;align-items:center;gap:8px;flex:none;margin:0 5px 0 0;font-weight:600;font-size:14px;cursor:pointer}
:is(#obsEnabled,#instantJoin,.room-switch){appearance:none;position:relative;margin:0;padding:0;width:38px;height:22px;flex:none;background:#a6a3b1;border:0;border-radius:12px;cursor:pointer}
:is(#obsEnabled,#instantJoin,.room-switch):after{content:"";position:absolute;width:16px;height:16px;border-radius:50%;background:white;top:3px;left:3px;box-shadow:0 1px 2px #0002}
:is(#obsEnabled,#instantJoin,.room-switch):checked{background:var(--purple)}
:is(#obsEnabled,#instantJoin,.room-switch):checked:after{left:19px}
:is(#obsEnabled,#instantJoin,.room-switch):focus-visible{outline:2px solid var(--purple);outline-offset:3px}
:is(#obsEnabled,#instantJoin,.room-switch):disabled{cursor:wait;opacity:.6}
.obsAddress input{margin:0;min-width:0;flex:1;font-size:13px;font-family:ui-monospace,monospace;color:#4d4865;background:#f7f8fc}
#obsBar [role=status]{font-size:13px;color:var(--muted);display:flex;align-items:center;gap:6px}
#obsBar [role=status]:before{content:"";display:block;width:8px;height:8px;flex:none;border-radius:50%;background:#a9a3b4}
#obsBar [data-online]:before{background:#1a996e}
#obsBar [data-error],#obsError,#roleError{color:#98451d}
#obsBar [data-error]:before{background:#b56124}
#obsCopyNote,#obsError{display:block;font-size:13px;margin:4px 0}
#obsCopyNote{color:var(--purple)}
#obsCopyNote:empty,#obsError:empty{display:none}
#obsEditor{border-block:1px solid var(--line);display:grid;grid-template-columns:minmax(0,1fr) 238px;gap:20px;padding:14px 0}
#obsHeading{justify-content:space-between;font-weight:600;margin-bottom:9px}
#obsHeading span{font-weight:400;font-size:12px;color:var(--muted)}
#obsWell{position:relative;display:grid;place-items:center;min-width:0;border-radius:7px;height:clamp(245px,43dvh,414px);background:#161826;overflow:hidden;padding:12px}
#obsCanvas{position:relative;touch-action:none;user-select:none;box-shadow:0 0 0 1px #ffffff46;
 background:conic-gradient(#32374b 25%,#2a2e40 0 50%,#32374b 0 75%,#2a2e40 0) 0 0/20px 20px}
#obsCanvas[data-key]{background:var(--key)}
#obsCanvas:before,#obsCanvas:after{position:absolute;content:"";pointer-events:none;inset:33.333% 0;border-block:1px solid #ffffff21}
#obsCanvas:after{inset:0 33.333%;border:0;border-inline:1px solid #ffffff21}
#obsCanvas[data-key]:before,#obsCanvas[data-key]:after{display:none}
#obsPet{position:absolute;z-index:1;display:grid;place-items:center;touch-action:none;user-select:none;cursor:move;outline:1.5px solid #ad96ff;background:#aa8aff0d}
#obsPet:focus-visible{outline:2px solid white}
#obsPetArt{pointer-events:none;position:absolute;inset:0}
:is(#obsPet,#obsWalkBox,#obsCapOutline) i{position:absolute;width:11px;height:11px;border:1px solid #6946df;background:white;border-radius:2px;touch-action:none}
:is(#obsPet,#obsWalkBox,#obsCapOutline) i:after{content:"";position:absolute;inset:-4px}
:is(#obsPet,#obsWalkBox,#obsCapOutline) i[data-handle^=s]{bottom:-6px}
:is(#obsPet,#obsWalkBox,#obsCapOutline) i[data-handle^=n]{top:-6px}
:is(#obsPet,#obsWalkBox,#obsCapOutline) i[data-handle$=e]{right:-6px}
:is(#obsPet,#obsWalkBox,#obsCapOutline) i[data-handle$=w]{left:-6px}
:is(#obsPet,#obsWalkBox,#obsCapOutline) i:is([data-handle=nw],[data-handle=se]){cursor:nwse-resize}
:is(#obsPet,#obsWalkBox,#obsCapOutline) i:is([data-handle=ne],[data-handle=sw]){cursor:nesw-resize}
#obsWalkBox{position:absolute;z-index:0;border:1.5px dashed #64e3cb;background:#45d4b70d;box-sizing:border-box;touch-action:none;pointer-events:none}
#obsWalkBox[data-editing]{pointer-events:auto;z-index:2;cursor:move;outline:none;background:#28ccba17;box-shadow:0 0 0 3000px #090c1f40}
#obsWalkBox[data-editing]:focus-visible{border-color:white}
#obsWalkBox:not([data-editing]) i,#obsCanvas[data-walk-edit] #obsPet i{display:none}
#obsCanvas[data-walk-edit] #obsPet{outline:none;background:none;pointer-events:none}
#obsWalkBox i{border-color:#147461}
#obsWell{isolation:isolate}
#obsHint{display:flex;align-items:center;justify-content:space-between;gap:6px;margin:7px 0 0;flex-wrap:wrap}
#obsHint label{display:flex;gap:5px;margin:0;align-items:center;font-size:13px}
#obsHint input{width:auto;margin:0;accent-color:var(--purple)}
#obsControls{min-width:0;display:flex;flex-direction:column;gap:10px;border:0;padding:0;margin:0}
#obsControls .row{gap:10px}
#obsControls .row>*{flex:1;min-width:0}
#obsControls label{display:block;font-size:13px;font-weight:500;margin:0}
#obsControls :is(input,select){padding:5px 7px;margin-top:4px;font-size:14px;font-variant-numeric:tabular-nums}
#obsControls input[type=range]{margin:0;accent-color:var(--purple);padding:0;height:22px}
#obsControls #obsSizeCaption{display:flex;gap:8px;align-items:center;justify-content:space-between;border-top:1px solid var(--line);padding-top:12px}
#obsSizeCaption input{width:100px;margin:0}
#obsControls button{font-size:13px;padding:6px 8px}
#obsControls .row:last-child{margin-top:auto}
#obsControls .obs-pane{display:flex;flex-direction:column;gap:8px;border:0;margin:0;padding:0;min-width:0;flex:1}
#obsControls #obsModes{gap:0;border-bottom:1px solid var(--line)}
#obsModes button{border:0;border-radius:0;border-bottom:2px solid transparent;background:none;padding:2px 4px 7px;color:var(--muted)}
#obsModes button[aria-pressed=true]{border-bottom-color:var(--purple);color:var(--purple);font-weight:600}
#obsModeWalk[data-set]:after{content:"";width:5px;height:5px;border-radius:50%;background:#1a996e}
#obsControls .walk-option{display:flex;align-items:center;gap:6px;line-height:26px}
#obsControls input[type=checkbox]{width:15px;height:15px;margin:0;padding:0;accent-color:var(--purple)}
#obsControls .walk-note{font-size:13px;color:var(--muted);margin:0;line-height:1.55}
#obsWalkFields[disabled]{opacity:.55}
#obsControls #obsSizeCaption{padding-top:7px}
#obsControls .obs-pane[hidden]{display:none}
@media(min-width:791px){#obsControls{min-height:410px}}
@media(max-height:740px){#panel[data-obs]{padding:12px 16px}#obsEditor{padding:10px 0}#obsBar{margin:9px 0}}
#obsControls #obsOutput{display:grid;grid-template-columns:minmax(0,1fr) minmax(0,1fr);gap:10px}
#obsStatusNote{color:var(--muted);font-size:13px}
@media(max-width:790px){#obsEditor{grid-template-columns:1fr;gap:12px}#obsControls .obs-pane:not(#obsWalkFields){display:grid;grid-template-columns:1fr 1fr}#obsBar{grid-template-columns:minmax(0,1fr) auto;gap:6px 10px}#obsBar .obsAddress{grid-column:1}#obsPower{grid-column:1/-1}#obsControls #obsSizeCaption{border:0;padding:0}}

#assistantConfirm label{display:flex;align-items:center;gap:8px}
#assistantConfirm input{width:84px;margin:0}
#assistantConfirm .row{justify-content:flex-end}
#assistantConfirm strong{overflow-wrap:anywhere}
@media(max-width:540px){
 .log>.row{gap:4px}
 .filters{padding:2px}
 .filters button{font-size:12px;gap:3px;padding:4px 5px}
 #expandEvents{font-size:12px;gap:2px}
 #assistantBar .state{font-size:12px}
}
@media(max-width:395px){
 .log #logTitle{display:none}
 .log .filters{margin-left:0}
 .log #expandEvents{margin-left:auto}
}
</style>

<div id="settingsError" role="alert"></div><div class="console">
<section class="controls" aria-label="直播控制台">
<div class="row title">
<div class="row roomControls">
<span class="state" id="live" role="status" aria-atomic="true">正在同步</span>
<span id="audience" hidden><i data-i="viewers"></i><span id="viewerCount"></span></span>
</div>
<div class="row tools">
<div class="row toolbar">
<button type="button" id="roomSettings" aria-haspopup="dialog" aria-controls="roomDialog"><i data-i="radio"></i>房间设置</button>
<button type="button" data-open="model" aria-haspopup="dialog"><i data-i="cpu"></i>模型接入</button>
<button type="button" data-open="obs" aria-haspopup="dialog"><i data-i="screen"></i>OBS</button>
<button class="primary" id="toggle"><i data-i="play"></i>启动采集</button>
</div>
</div>
</div>
</section>
<div class="grid">
<div class="left">
<section class="log">
<div class="row"><h2 id="logTitle"><i data-i="chat"></i>互动记录</h2><div class="filters end" aria-label="筛选互动记录"><button aria-pressed="true">全部</button><button>进场</button><button>聊天</button><button id="giftTab">礼物</button><button id="assistantTab" aria-pressed="false" aria-controls="feedbackTable">助理</button></div>
<button type="button" class="bare" id="expandEvents" aria-haspopup="dialog" aria-expanded="false" aria-controls="eventDialog"><i data-i="expand"></i>展开明细</button></div>
<div id="events" tabindex="0" role="region" aria-label="互动明细">
<table id="interactionTable" aria-labelledby="logTitle">
<thead><tr><th scope="col">时间</th><th scope="col">类型</th><th scope="col">昵称</th><th scope="col">互动内容</th></tr></thead>
<tbody id="eventRows" aria-live="polite"></tbody>
</table>
<table id="feedbackTable" aria-label="助理反馈" hidden>
<thead><tr><th scope="col">时间</th><th scope="col">类型</th><th scope="col">昵称</th><th scope="col">发言内容</th></tr></thead>
<tbody id="feedbackRows" aria-live="polite"></tbody>
</table>
</div>
<div id="petSpeech" role="group" aria-label="宠物手动发言">
<input type="text" id="petSpeechText" placeholder="输入文字，让宠物说话" aria-label="宠物发言内容" aria-describedby="petSpeechStatus" autocomplete="off" spellcheck="false" enterkeyhint="send">
<span id="petSpeechStatus" role="status"></span>
<button type="button" id="petSpeak" class="primary" disabled><i data-i="volume"></i>发言</button>
<button type="button" id="petSpeechStop" aria-label="停止手动发言" hidden>停止</button>
</div>
</section>
</div>
<dialog id="eventDialog" aria-label="互动记录明细"></dialog>
<section class="preview">
<div class="row pet-head"><h2><i data-i="paw"></i>宠物预览</h2>
<button id="petMake" aria-haspopup="dialog">制作</button>
<button id="petImport" data-help="导入包含 pet.json 和 sprites.png 的 ZIP" disabled>导入</button>
<input type="file" id="petUpload" accept=".zip,application/zip" hidden></div>
<div class="pet-picker"><select id="petSelect" aria-label="当前宠物" disabled><option>正在读取宠物…</option></select>
<button id="petEdit" aria-haspopup="dialog" disabled>动作设置</button></div>
<div id="streamPreviews">
${previewMarkup('stream','横屏')}
${previewMarkup('portrait','竖屏')}
</div>
<div class="actions" role="group" aria-label="发送动作到 OBS 视频流"></div>
<button class="setting" id="petRate" aria-haspopup="dialog" disabled><i data-i="clock"></i>频率与权重<span class="end" id="petRateValue"></span><i data-i="right"></i></button>
<div class="row persona-settings"><button class="setting" data-open="role"><i data-i="user"></i>角色设定<span class="end" id="nameText"></span><i data-i="right"></i></button>
<button id="visionOpen" type="button" class="setting" aria-haspopup="dialog" aria-controls="visionDialog"><i data-i="eye"></i>视觉感知<i data-i="right"></i></button></div>
<label class="setting voice-setting" for="assistantVoice"><i data-i="logo"></i>助理音色
<select id="assistantVoice" disabled><option value="">正在加载音色…</option></select>
</label>
<div id="assistantBar"><span class="state" id="assistantLabel" role="status"></span><div class="feedback-choices" id="liveChoices" role="group" aria-label="本次助理反馈" hidden></div><button class="primary" id="assistantToggle" disabled>启动助理</button></div>
</section>
</div>
</div>
<dialog id="roomDialog" aria-labelledby="roomTitle">
<form id="roomForm">
<header><h2 id="roomTitle">房间设置</h2><button type="button" class="bare" id="roomClose" aria-label="关闭房间设置"><i data-i="close"></i></button></header>
<label for="room">抖音直播间 ID</label>
<div class="row"><input id="room" pattern="[0-9]{1,24}" inputmode="numeric" maxlength="24" autocomplete="off" title="1 至 24 位数字">
<button id="check" type="button"><i data-i="refresh"></i>检测状态</button></div>
<div id="roomDetail" role="status"></div>
<div id="roomOptions">
 <div class="row">
  <label for="roomCheckEnabled">定时检查</label>
  <label class="seconds">每 <input id="roomCheckSeconds" type="number" required min="15" max="3600" step="1" value="60" aria-label="检测间隔（秒）" title="15 至 3600 秒"> 秒</label>
  <input type="checkbox" class="room-switch" role="switch" id="roomCheckEnabled">
 </div>
 <div class="row">
  <label for="autoCollect">自动采集</label><small id="autoCollectState"></small>
  <input type="checkbox" class="room-switch" role="switch" id="autoCollect" aria-describedby="autoCollectState">
 </div>
 <div class="row">
  <label for="autoAssistant">自动开启助理</label><small id="autoAssistantState"></small>
  <input type="checkbox" class="room-switch" role="switch" id="autoAssistant" aria-describedby="autoAssistantState">
 </div>
</div>
<div id="roomSaveError" role="alert"></div>
<footer><span class="state" id="liveStatus" role="status">正在同步</span>
<button id="roomDone" class="primary" type="submit">完成</button></footer>
</form>
</dialog>
<dialog id="visionDialog" aria-labelledby="visionTitle">
<form id="visionForm">
<header class="row"><h2 id="visionTitle"><i data-i="eye"></i>视觉感知</h2>
<button id="visionClose" type="button" class="bare end" aria-label="关闭视觉感知设置"><i data-i="close"></i></button></header>
<div class="row vision-power">
<label for="visionEnabled">允许助理查看画面</label>
<span class="state end" id="visionState" role="status"></span>
<input type="checkbox" class="room-switch" role="switch" id="visionEnabled" aria-describedby="visionScope">
</div>
<label>识图模型<select id="visionObserver" aria-describedby="visionScope"></select></label>
<div id="visionScope"></div>
<div class="vision-grid">
<label>接入方式<select id="visionMode"><option value="listener">OBS 推流到服务器</option><option value="caller">服务器拉取 OBS</option></select></label>
<label>截图尺寸<select id="visionSize">
<option value="1280x720">1280 × 720</option><option value="960x540">960 × 540</option><option value="640x360">640 × 360</option>
<option value="720x1280">720 × 1280</option><option value="540x960">540 × 960</option><option value="360x640">360 × 640</option>
</select></label>
</div>
<label><span id="visionAddressLabel">SRT 输入地址</span>
<input id="visionAddress" type="text" maxlength="160" spellcheck="false" autocomplete="off" autocapitalize="none" placeholder="srt://192.168.1.20:10080" aria-describedby="visionAddressNote"></label>
<p id="visionAddressNote"></p>
<div id="visionPeerRow" hidden><label for="visionPeer">OBS 端地址</label>
<div class="row"><input id="visionPeer" readonly spellcheck="false"><button type="button" id="visionCopy">复制</button></div></div>
<fieldset><legend>附图时机</legend><div class="row">
<label><input id="visionChat" type="checkbox">聊天</label>
<label><input id="visionTimer" type="checkbox">定时思考</label>
<label><input id="visionJoin" type="checkbox">进场推理</label>
</div></fieldset>
<label class="row"><input type="checkbox" id="visionDedup">跳过重复画面</label>
<div role="alert" id="visionError"></div>
<footer class="row"><span id="visionCounts"></span><button type="submit" class="primary end" id="visionSave">保存</button></footer>
</form>
</dialog>
<dialog id="assistantConfirm" aria-labelledby="assistantConfirmTitle">
<form id="assistantConsent">
<h2 id="assistantConfirmTitle">启动助理</h2>
<p id="autoAssistantScope" hidden></p>
<p>允许将新增进场、聊天、角色设定及动作信息发送至 <strong id="assistantTarget"></strong>。<span id="visionConsent"></span>新互动会提前触发思考，无新消息时也会按间隔调用模型并消耗额度。</p>
<label class="obs-choice"><input type="checkbox" id="assistantObs">输出助理反馈到 OBS</label>
<div class="feedback-choices" id="startChoices" role="group" aria-label="允许的反馈类型"></div>
<div class="row"><button type="button" id="assistantDismiss">取消</button><button type="submit" class="primary">确认启动</button></div>
</form>
</dialog>
<dialog id="panel" aria-labelledby="heading"><form id="settings"><div class="row"><h2 id="heading"></h2><button id="visionInObs" type="button" aria-haspopup="dialog" aria-controls="visionDialog" hidden><i data-i="eye"></i>视觉感知</button><button class="bare end" type="button" id="close" aria-label="关闭"><i data-i="close"></i></button></div><div id="fields"></div><footer class="row"><button id="roleDefault" type="button" hidden>恢复默认</button><button class="primary" id="apply">确定</button></footer></form></dialog>`

const $ = selector => root.querySelector(selector)
const icons = {
 eye:'M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12ZM15 12a3 3 0 1 1-6 0 3 3 0 0 1 6 0',
 nod:'M5 6l7 7 7-7M5 12l7 7 7-7',
 bow:'M5 6h8a6 6 0 0 1 6 6v5m-5-4 5 5 4-5M4 19h7',
 shake:'M2 12h20M6 8l-4 4 4 4m12-8 4 4-4 4',
 clock:'M21 12a9 9 0 1 1-18 0a9 9 0 0 1 18 0M12 7v5l3 2',
 logo:'M3 10v4m4-8v12m5-16v20m5-15v10m4-8v6',
 help:'M22 12a10 10 0 1 1-20 0a10 10 0 1 1 20 0M9 9a3 3 0 1 1 5 2.2Q12 12 12 14m0 3h.1',
 pause:'M8 5v14M16 5v14',shrink:'M3 9h6V3m6 0v6h6m0 6h-6v6M9 21v-6H3',
 play:'M6 4L20 12L6 20Z',stop:'M5 5H19V19H5Z',
 viewers:'M15 20v-2a5 5 0 0 0-5-5H7a5 5 0 0 0-5 5v2M12 6.5a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0M16 3a3.5 3.5 0 0 1 0 7M18 13a5 5 0 0 1 4 5v2',
 radio:'M5 5a10 10 0 0 0 0 14M19 5a10 10 0 0 1 0 14M8 8a6 6 0 0 0 0 8M16 8a6 6 0 0 1 0 8M14 12a2 2 0 1 1-4 0a2 2 0 1 1 4 0',
 refresh:'M21 4v6h-6M3 20v-6h6M4 9a8.5 8.5 0 0 1 16-1l1 2M3 14l1 2a8.5 8.5 0 0 0 16-1',
 cpu:'M5 5H19V19H5ZM9 9h6v6H9ZM9 2v3m6-3v3M9 19v3m6-3v3M2 9h3m-3 6h3m14-6h3m-3 6h3',
 screen:'M4 4h16q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V6q0-2 2-2ZM12 18v3m-4 0h8',
 right:'M9 6l6 6-6 6',chat:'M20 17q2-1 2-4V6q0-3-3-3H5Q2 3 2 6v8q0 3 3 3h1v4l6-4h8ZM7 8h10M7 12h6',
 paw:'M5 14Q12 3 19 14Q24 22 15 20Q12 19 9 20Q0 22 5 14ZM10 5a1.6 2 0 1 1-3 0a1.6 2 0 1 1 3 0M17 5a1.6 2 0 1 1-3 0a1.6 2 0 1 1 3 0M5 10a1.5 2 0 1 1-3 0a1.5 2 0 1 1 3 0M22 10a1.5 2 0 1 1-3 0a1.5 2 0 1 1 3 0',
 volume:'M2 9h4l6-5v16l-6-5H2ZM16 8a6 6 0 0 1 0 8M19 5a10 10 0 0 1 0 14',
 mute:'M2 9h4l6-5v16l-6-5H2ZM16 9l6 6m0-6-6 6',expand:'M3 9V3h6m6 0h6v6m0 6v6h-6m-6 0H3v-6',
 coffee:'M3 9h14v7q0 5-5 5H8q-5 0-5-5ZM17 10h2a3 3 0 0 1 0 6h-2M6 3v2m4-3v3m4-2v2',
 hand:'M5 13V7a1.6 1.6 0 0 1 3 0v5-8a1.6 1.6 0 0 1 3 0v7-8a1.6 1.6 0 0 1 3 0v8-6a1.6 1.6 0 0 1 3 0v9l2-3q3-2 3 1l-4 7q-6 7-12 0l-4-7q0-3 3 1Z',
 smile:'M22 12a10 10 0 1 1-20 0a10 10 0 1 1 20 0M8 14q4 6 8 0M9 9h.1M15 9h.1',
 user:'M16 7a4 4 0 1 1-8 0a4 4 0 1 1 8 0M4 21q0-7 8-7t8 7',close:'M6 6l12 12M18 6L6 18'
}
function icon(key){
 return '<svg aria-hidden="true" viewBox="0 0 24 24" class="'+(key==='right'?'arrow':'')+'"><path d="'+icons[key]+'"/></svg>'
}
root.querySelectorAll('[data-i]').forEach(el=>el.outerHTML=icon(el.dataset.i))
// The live selection is independent of the workbench audition selector.
const assistantVoice = $('#assistantVoice')
let preferences=null, preferencesVersion='', preferenceTask=null, preferenceRead=null
let pendingChanges={}, preferenceTimer
let monitorAvailable=true,roomStarting=false,roomHeld=false,newRoom=null
const preferenceError=$('#settingsError')
async function preferenceRequest(body){
 const response=await fetch('/api/models/preferences',{
  method:body?'POST':'GET',cache:'no-store',redirect:'error',
  signal:AbortSignal.timeout(8000),keepalive:!!body,
  headers:body?{'X-Live-Helper':'models','Content-Type':'application/json'}:{},
  body:body?JSON.stringify(body):undefined
 })
 const result=await response.json().catch(()=>null)
 if(!response.ok||!result?.settings){
  const error=new Error(result?.detail||'控制台配置不可用')
  error.stale=response.status===409
  throw error
 }
 return result
}
function preferenceFailure(error){
 const message=error.name==='Error'?error.message:'配置保存失败，请检查连接'
 preferenceError.textContent=message
 const visible=root.querySelector('dialog[open] :is(#visionError,#roleError,#obsError,#petPromptNote,#petTimingError)')
 if($('#visionDialog').open)$('#visionError').textContent=visionText(message)
 else if(visible)visible.textContent=message
 if($('#roomDialog').open)$('#roomSaveError').textContent=message
}
function restorePreferences(data){
 const first=!preferencesVersion
 preferencesVersion=data.revision
 preferences={...data.settings,...pendingChanges}
 const cfg=preferences
 monitorAvailable=data.room_monitor_available!==false
 if(data.default_role)defaultRole=[data.default_role.name,data.default_role.prompt]
 streamPreview?.audio(cfg)
 if(!activeRun&&!Object.hasOwn(pendingChanges,'room_id')&&
    (first&&!$('#room').value||!first&&!$('#roomDialog').open&&!pending)&&$('#room').value!==cfg.room_id){
    $('#room').value=cfg.room_id
    clearRoom()
    controls()
    if(!pending)update('status')
 }
 config.role[3]=cfg.role?[cfg.role.name,cfg.role.prompt]:defaultRole
 $('#nameText').textContent=config.role[3][0]
 if(!assistant?.active?.obs&&!assistantBusy)assistantVoice.value=cfg.voice_id||''
 if($('#petPrompt')&&cfg.pet_prompt!=null&&!$('#petMaker').open)$('#petPrompt').value=cfg.pet_prompt
 if(first&&cfg.tab&&tabKeys.includes(cfg.tab))switchRecords(filters[tabKeys.indexOf(cfg.tab)],false)
 if(first){
    host.initialStudio={voice:cfg.audition_voice_id,emotion:cfg.audition_emotion,show:cfg.voice_studio,visitors:cfg.visitor_page}
    host.restoreAudition?.(host.initialStudio)
 }
 assistantControls()
}
function loadPreferences(){
 if(preferenceRead)return preferenceRead
 if(preferenceTask||Object.keys(pendingChanges).length&&preferencesVersion)return
 preferenceRead=preferenceRequest().then(data=>{
   if(!preferenceTask||!preferencesVersion)restorePreferences(data)
   preferenceError.textContent=''
   return true
 }).catch(error=>{preferenceFailure(error);return false}).finally(()=>{preferenceRead=null})
 return preferenceRead
}
function remember(changes,delay=0){
 if(preferences)Object.assign(preferences,changes)
 Object.assign(pendingChanges,changes)
 clearTimeout(preferenceTimer)
 if(delay){preferenceTimer=setTimeout(flushPreferences,delay);return}
 return flushPreferences()
}
function flushPreferences(){
 clearTimeout(preferenceTimer)
 if(preferenceTask)return preferenceTask
 if(!Object.keys(pendingChanges).length)return Promise.resolve(!!preferencesVersion&&!preferenceError.textContent)
 if(!preferencesVersion)return Promise.resolve(loadPreferences()).then(ok=>ok?flushPreferences():false)
 preferenceTask=(async()=>{
   while(Object.keys(pendingChanges).length){
    const delta=pendingChanges
    pendingChanges={}
    try{
      const saved=await preferenceRequest({revision:preferencesVersion,...delta})
      preferencesVersion=saved.revision
      preferences={...saved.settings,...pendingChanges}
      preferenceError.textContent=''
       $('#roomSaveError').textContent=''
       roomOptions()
    }catch(error){
       // Never retry an unsuccessful grant on an unrelated edit.
       if(error.stale||delta.auto_assistant||delta.auto_collect||delta.vision){
        try{restorePreferences(await preferenceRequest())}catch{}
      }else pendingChanges={...delta,...pendingChanges}
      preferenceFailure(error)
      return false
    }
   }
   return true
 })().finally(()=>{preferenceTask=null})
 return preferenceTask
}
// A vision grant is explicit. Never put it back in the generic autosave
// queue after a rejected request or replay it against a different model.
const visionDialog=$('#visionDialog'), visionForm=$('#visionForm')
const visionText=(source,...values)=>typeof t==='function'?t(source,...values):source.replace(/\{(\d+)\}/g,(_,i)=>values[i])
if(typeof localizeElements==='function'){
 localizeElements(visionDialog)
 localizeElements($('#visionOpen'))
 localizeElements($('#visionInObs'))
}
const visionFields=['chat','timer','join','dedup']
const visionField=key=>$('#vision'+key[0].toUpperCase()+key.slice(1))
let visionGrant=null, visionSaving=false
function visionStatus(){
 const v=assistant?.vision
 const mode=v?.status||'off'
 const reason=({auth:'识图授权失效',rejected:'模型拒绝图片',denied:'识图权限不足',limited:'识图限流',timeout:'识图超时',invalid:'描述格式错误',unavailable:'识图服务不可用'})[v?.reason]
 const problem=reason&&!v?.working&&['receiving','text_only'].includes(mode)
 const name=problem?visionText(reason):mode==='receiving'&&v?.working?visionText('正在识图'):visionText(({off:'已关闭',waiting:'等待视频',retrying:'正在重连',stale:'画面已过期',receiving:'正在接收',text_only:'模型未接收 · 仅文字',encode_failed:'截图失败 · 仅文字'})[mode]||'等待视频')
 for(const id of ['#visionOpen','#visionInObs']){
  const button=$(id)
  button.toggleAttribute('data-on',mode==='receiving'&&!problem)
  button.title=visionText('视觉感知')+' · '+name
 }
 $('#visionState').classList.toggle('good',mode==='receiving'&&!problem)
 if($('#visionState').textContent!==name)$('#visionState').textContent=name
 $('#visionCounts').textContent=mode==='off'?'':v.independent?
   visionText('识图 {0} 次 · 主聊天确认 {1} 次 · 跳过重复 {2} 次',v.sent,v.accepted,v.skipped):
   visionText('已附图 {0} 次 · 跳过重复 {1} 次',v.sent,v.skipped)
}
function visionAddress(){
 const raw=$('#visionAddress').value.trim()
 const match=/^srt:\/\/((?:[0-9]{1,3}\.){3}[0-9]{1,3}:[0-9]{1,5})(?:\?([^#]+))?$/.exec(raw)
 if(!match)return
 const params=new URLSearchParams(match[2]||'')
 if([...params.keys()].some(k=>!['mode','latency'].includes(k)||params.getAll(k).length!==1)||
   params.has('mode')&&!['caller','listener'].includes(params.get('mode'))||
   params.has('latency')&&!/^\d+$/.test(params.get('latency')))return
 const base='srt://'+match[1]
 const suffix=params.has('latency')?'&latency='+params.get('latency'):''
 return {mode:params.get('mode'),url:mode=>base+'?mode='+mode+suffix}
}
function syncVisionAddress(readMode=false){
 const address=visionAddress(),mode=$('#visionMode')
 if(address?.mode){
  if(readMode)mode.value=address.mode
  else if(mode.value!==address.mode)$('#visionAddress').value=address.url(mode.value)
 }
 const listen=mode.value==='listener'
 $('#visionAddressLabel').textContent=visionText(listen?'服务器 SRT 监听地址':'OBS 的 SRT 地址')
 $('#visionAddressNote').textContent=visionText(listen?'填写服务器局域网 IPv4 和独立端口。请勿使用宠物输出端口。':'填写 OBS 所在电脑的局域网 IPv4 和监听端口。')
 $('#visionPeerRow').hidden=!address
 $('#visionPeer').value=address?address.url(listen?'caller':'listener'):''
 $('#visionCopy').textContent=visionText('复制')
}
function visionChoices(value){
 const field=$('#visionObserver')
 field.replaceChildren()
 const choices=visionGrant.choices
 const key=m=>m.provider+':'+m.model
 for(const choice of choices){
   field.add(new Option(visionText('独立识图 · {0} · {1}',choice.name,choice.model),key(choice)))
 }
 const direct=['codex','openai'].includes(visionGrant.provider)
 if(direct)field.add(new Option(visionText('主聊天直接看图 · {0}',visionGrant.name+' · '+visionGrant.model),'direct'))
 // Never silently redirect a saved grant to a different destination.
 if(value?.observer)field.value=key(value.observer)
 else if(value&&direct)field.value='direct'
 else {
   const first=choices.find(m=>m.provider==='codex'&&key(m)===key(visionGrant))||
     choices.find(m=>m.provider==='codex')||choices.find(m=>key(m)===key(visionGrant))||choices[0]
   if(first)field.value=key(first)
 }
 if(!field.value){
   field.add(new Option(visionText('请选择已测试的识图模型'),'',true,true))
   field.value=''
 }
}
function selectedObserver(){
 const item=visionGrant.choices.find(m=>m.provider+':'+m.model===$('#visionObserver').value)
 if(item)return {provider:item.provider,model:item.model}
}
function visionControls(){
 const problem=!visionGrant?.room?'请先在房间设置中填写房间号':
   !visionGrant.ready?'请先连接并测试模型':
   !$('#visionObserver').value?'请选择已测试的识图模型':''
 const enabled=$('#visionEnabled')
 enabled.disabled=!!problem&&!enabled.checked
 const main=visionGrant.name+' · '+visionGrant.model
 $('#visionScope').textContent=problem?visionText(problem):selectedObserver()?
   visionText('主聊天 {0} 只收到文字描述。识图另计用量，不传音频。',main):
   visionText('开启后会向 {0} 发送画面截图，可能保留在模型会话中。不会发送音频。',main)
 $('#visionAddress').required=enabled.checked
 $('#visionSave').textContent=visionText(enabled.checked&&!preferences.vision?.enabled?'保存并启用':'保存')
}
async function openVision(){
 if(visionSaving||visionDialog.open)return
 if(!preferencesVersion)await loadPreferences()
 if(!await flushPreferences()||!preferences||visionDialog.open)return
 const value=preferences.vision||{address:'',size:'1280x720',enabled:false,chat:true,timer:true,join:false,dedup:true}
 visionGrant={revision:assistant?.revision,provider:assistant?.provider,model:assistant?.model,
              name:assistant?.name||assistant?.provider,ready:assistant?.ready,room:preferences.room_id,
              choices:assistant?.vision_models||[]}
 visionChoices(preferences.vision)
 $('#visionEnabled').checked=value.enabled
 $('#visionAddress').value=value.address
 $('#visionMode').value='listener'
 $('#visionSize').value=value.size
 for(const key of visionFields)visionField(key).checked=value[key]
 $('#visionError').textContent=''
 syncVisionAddress(true)
 visionControls()
 visionStatus()
 visionDialog.showModal()
}
$('#visionOpen').onclick=$('#visionInObs').onclick=openVision
$('#visionClose').onclick=()=>visionDialog.close()
$('#visionEnabled').onchange=$('#visionObserver').onchange=visionControls
$('#visionAddress').oninput=()=>syncVisionAddress(true)
$('#visionMode').onchange=()=>syncVisionAddress()
$('#visionCopy').onclick=async()=>{
 const field=$('#visionPeer')
 try{await navigator.clipboard.writeText(field.value)}catch{
   field.focus();field.select()
   if(!document.execCommand('copy'))return
 }
 $('#visionCopy').textContent=visionText('已复制')
}
visionForm.onsubmit=async e=>{
 e.preventDefault()
 if(visionSaving)return
 const enabled=$('#visionEnabled').checked, address=visionAddress()
 const vision={enabled,address:address?.url($('#visionMode').value)||'',size:$('#visionSize').value}
 const observer=selectedObserver()
 if(observer)vision.observer=observer
 for(const key of visionFields)vision[key]=visionField(key).checked
 const error=$('#visionError')
 error.textContent=''
 if(!address&&($('#visionAddress').value.trim()||enabled)){
  error.textContent=visionText('请填写局域网 SRT 地址，仅支持 IPv4、端口、mode 和 latency')
  $('#visionAddress').focus()
  return
 }
 if(enabled&&!observer&&$('#visionObserver').value!=='direct'){
   error.textContent=visionText('请选择已测试的识图模型')
   return
 }
 if(enabled&&!vision.chat&&!vision.timer&&!vision.join){
  error.textContent=visionText('请至少选择一种附图时机')
  return
 }
 if(enabled&&(!visionGrant.revision||visionGrant.revision!==assistant?.revision||visionGrant.room!==preferences.room_id)){
   error.textContent=visionText('房间或模型已变化，请重新打开设置')
   return
 }
 visionSaving=true
 $('#visionSave').disabled=true
 try{
   if(!await flushPreferences())return
   if(enabled&&visionGrant.room!==preferences.room_id){
     error.textContent=visionText('房间或模型已变化，请重新打开设置')
     return
   }
   const update={vision}
   if(enabled)update.model_revision=visionGrant.revision
   if(!await remember(update))return
   visionDialog.close()
   syncAssistant()
 }finally{
   visionSaving=false
   $('#visionSave').disabled=false
 }
}
host.saveStudio=remember
window.addEventListener('pagehide',flushPreferences)
document.addEventListener('visibilitychange',()=>{if(document.hidden)flushPreferences()})

host.setVoices = voices => {
 const selected = assistant?.active?.obs ? assistant.active.voice_id : preferences?.voice_id??assistantVoice.value
 const prompt = new Option(voices.length ? '不播报' : '暂无已保存音色', '')
 assistantVoice.replaceChildren(prompt, ...voices.map(v => new Option(v.name, v.id)))
 assistantVoice.disabled = !voices.length || assistantBusy
 if (voices.some(v => v.id === selected)) assistantVoice.value = selected
 speechControls()
}
host.voiceLoadFailed = () => {
 if (assistantVoice.disabled) assistantVoice.replaceChildren(new Option('加载失败，请刷新重试', ''))
}
assistantVoice.onchange=()=>{
 const task=assistant?.active
 if(assistantBusy)return
 if(!task?.obs){
   speechControls()
   return remember({voice_id:assistantVoice.value})
 }
 syncAssistant('/voice',{id:task.id,version:task.voice_version,voice_id:assistantVoice.value})
}
const petController=window.installLivePet?.(root,icon,()=>syncAssistant(),remember,flushPreferences)
const streamPreview=window.installStreamPreview?.(root,icon,view=>petController.setStream(true,undefined,view),remember)
const logSection=$('.log')
const eventDialog=$('#eventDialog')
const expandEvents=$('#expandEvents')
const eventList=$('#events')
// One bounded, independent list for visible decisions. Collection polling
// continues while this tab is selected and never submits a model request.
const assistantTab=$('#assistantTab')
const assistantToggle=$('#assistantToggle')
const assistantConfirm=$('#assistantConfirm')
const isAssistant=()=>assistantTab.getAttribute('aria-pressed')==='true'
let assistant=null, assistantBusy=false, assistantRead=false, assistantRevision=0
let assistantDraft=null, assistantError='', feedbackVersion=''
const positions={}
function currentRows(){return isAssistant()?$('#feedbackRows'):$('#eventRows')}
function headerBottom(){return currentRows().closest('table').querySelector('th').getBoundingClientRect().bottom}
function modelTitle(v){return v?.name ? v.name+(v.model&&v.model!=='default'?' · '+v.model:'') : ''}
const choiceTypes=[['walk','行走'],['animate','动作'],['speak','语音'],['bubble','气泡']]
const startChoices=$('#startChoices'),liveChoices=$('#liveChoices')
const weightPanel=$('#feedbackWeights'),weightFields=[],instantJoin=$('#instantJoin'),speechMotion=$('#speechMotion')
let preferVoice=true, changingFeedback=false
function newChoice(key,text){
 const label=document.createElement('label'),box=document.createElement('input')
 box.type='checkbox'
 box.name=key
 label.append(box,text)
 return label
}
for(const container of [startChoices,liveChoices]){
 for(const [key,text] of choiceTypes)container.append(newChoice(key,text))
}
function choices(el){
 return Object.fromEntries(Array.from(el.querySelectorAll('input'),box=>[box.name,box.checked]))
}
function hasWalkArea(){
 const obs=assistant?.obs
 return !!((!obs?.enabled||obs.landscape?.enabled!==false)&&assistant?.canvas?.walk_area||
   obs?.portrait?.enabled&&assistant?.portrait_canvas?.walk_area)
}
function showChoices(el,value,voice,locked=false){
 for(const box of el.querySelectorAll('input')){
  const unavailable=box.name==='speak'&&!voice
  box.disabled=locked||unavailable
  box.checked=!unavailable&&!!(value[box.name]??(box.name==='walk'&&value.animate))
  box.parentElement.title=unavailable?'需在启动时允许 OBS 输出，并选择助理音色':
    box.name==='walk'?(hasWalkArea()?'按独立几率在 OBS 范围内行走，不占用主要反馈':'需先在 OBS 设置行走范围'):
    box.name==='animate'?'普通动作及语音、气泡的配套动作':box.name==='bubble'?'展示文字气泡和语音字幕':'使用已选音色播报'
 }
}
function unavailableReason(key,task){
 if(key==='walk'&&!hasWalkArea())return '未设范围'
 if(key==='animate'&&assistant?.has_gestures===false)return '无动作'
 if(key==='speak'){
   if(!(task?task.obs:preferences?.obs))return '未开输出'
   if(!(task?task.voice_id:assistantVoice.value))return '未选音色'
   if(assistant?.obs?.encoding===false)return '未编码'
 }
 return ''
}
function renderWeight({key,field,box,out}){
 const reason=unavailableReason(key,assistant?.active)
 box.parentElement.title=reason||field.title
 if(key==='walk')field.setAttribute('aria-valuetext',field.value+'%')
 if(out.value!==field.value)out.value=field.value
 field.toggleAttribute('data-off',!box.checked||!!reason||!field.valueAsNumber)
}
function showWeights(){
 if(!weightPanel||!$('#petTiming').open)return
 const task=assistant?.active,flags=task?.feedback||preferences?.feedback
 const weights=preferences?.feedback_weights
 const locked=assistantBusy||changingFeedback||!flags||!weights
 if(speechMotion){
   speechMotion.disabled=!preferences
   const mode=preferences?.speech_motion||'auto'
   if(speechMotion.value!==mode)speechMotion.value=mode
 }
 if(instantJoin){
   instantJoin.checked=preferences?.instant_join!==false
   instantJoin.disabled=!preferences
   const voiceStatus=$('#instantJoinStatus')
   if(voiceStatus){
     voiceStatus.textContent=instantJoin.checked?({preparing:'迎宾语音准备中',ready:'迎宾语音就绪',failed:'迎宾语音未就绪'}[task?.instant_voice]||''):''
     voiceStatus.title=task?.last_welcome_ms!=null?'上次进场到编码 '+task.last_welcome_ms+' 毫秒':''
   }
 }
 for(const row of weightFields){
   const {key,box,field}=row
   if(!assistantBusy&&!changingFeedback)box.checked=!!flags?.[key]
   box.disabled=locked||!!(task&&key==='speak'&&!(task.obs&&task.voice_id))
   field.disabled=locked
   if(weights&&field.value!==String(weights[key]))field.value=weights[key]
   renderWeight(row)
 }
}
async function changeFeedback(key,checked){
 const task=assistant?.active
 if(assistantBusy||changingFeedback||!preferences)return
 if(!task){
   remember({feedback:{...preferences.feedback,[key]:checked}})
   return
 }
 // A live switch also saves a new preferences revision. Finish any weight
 // write first and read back that revision before accepting another edit.
 changingFeedback=true
 assistantControls()
 try{
   if(!await flushPreferences())return
   await syncAssistant('/feedback',{id:task.id,version:task.feedback_version,feedback:{...task.feedback,[key]:checked}})
   await preferenceRead
 }finally{
   changingFeedback=false
   assistantControls()
   if(assistantError&&$('#petTiming')?.open)$('#petTimingError').textContent=assistantError
 }
}
if(speechMotion)speechMotion.onchange=async()=>{
 if(!await remember({speech_motion:speechMotion.value}))showWeights()
}
if(instantJoin)instantJoin.onchange=async()=>{
 if(!await remember({instant_join:instantJoin.checked}))showWeights()
}
if(weightPanel){
 for(const [key,text] of choiceTypes){
   const walking=key==='walk'
   const label=newChoice(key,walking?'行走几率':text),box=label.firstChild
   const field=document.createElement('input'),out=document.createElement('output')
   field.type='range'
   field.min='0'
   field.max='100'
   field.step='1'
   field.id='weight-'+key
   field.setAttribute('aria-label',walking?'行走几率':text+'权重')
   if(walking)field.title='每轮思考单独抽取，100 表示每轮都可行走'
   out.setAttribute('for',field.id)
   out.setAttribute('aria-hidden','true')
   if(walking)weightPanel.prepend(label,field,out)
   else weightPanel.append(label,field,out)
   const row={key,box,field,out}
   weightFields.push(row)
   box.onchange=()=>{
     renderWeight(row)
     changeFeedback(key,box.checked)
   }
   field.oninput=()=>{
     renderWeight(row)
     if(preferences?.feedback_weights){
       remember({feedback_weights:{...preferences.feedback_weights,[key]:field.valueAsNumber}},300)
     }
   }
   field.onchange=flushPreferences
 }
 $('#petRate').addEventListener('click',()=>{showWeights();syncAssistant()})
 $('#petTiming').addEventListener('close',flushPreferences)
}
startChoices.onchange=e=>{
 if(e.target.name==='speak')preferVoice=e.target.checked
 updateStartOptions()
 saveStartOptions()
}
liveChoices.onchange=e=>changeFeedback(e.target.name,e.target.checked)
function feedbackPaused(task){
 return task?.feedback&&!choiceTypes.some(([key])=>task.feedback[key]&&preferences?.feedback_weights?.[key]!==0&&!unavailableReason(key,task))
}
// Manual lines are ephemeral. Only the ticket is polled; typing does not
// change preferences, send a model turn or enter either conversation log.
const lineInput=$('#petSpeechText'), lineSend=$('#petSpeak'), lineStop=$('#petSpeechStop'), lineStatus=$('#petSpeechStatus')
const speechPhases={queued:'等待播报',preparing:'合成中',offered:'准备播报',starting:'准备播报',playing:'播报中'}
let lineTicket=null, lineBusy=false, composingLine=false, lineMessage='', lineFailed=false, lineTimer
function lineNotice(message='',failed=false){
 clearTimeout(lineTimer)
 lineMessage=message
 lineFailed=failed
 if(message&&!failed)lineTimer=setTimeout(()=>{lineMessage='';speechControls()},2600)
}
function pendingLine(){
 const item=assistant?.obs?.manual_speech
 if(lineTicket&&item?.id!==lineTicket.id)return lineTicket
 return item&&Object.hasOwn(speechPhases,item.state)?item:null
}
function readSpeechReceipt(obs){
 if(!lineTicket||lineBusy)return
 const item=obs?.manual_speech
 if(item?.id!==lineTicket.id){
   if(Date.now()-lineTicket.at<9000)return
   lineNotice('发言状态已变化，请核对视频流',true)
 }else if(Object.hasOwn(speechPhases,item.state)){
   return
 }else if(item.state==='ended'){
   lineNotice('已送入视频流')
 }else{
   if(!lineInput.value&&item.state!=='unknown')lineInput.value=lineTicket.text
   const notes={busy:'合成引擎忙，请重试',cancelled:'已取消',unknown:'播放中断，请核对视频流'}
   lineNotice(notes[item.state]||'未能播报，请检查音色和视频流',item.state!=='cancelled')
 }
 lineTicket=null
}
function speechControls(){
 const text=lineInput.value.trim(), item=pendingLine(), obs=assistant?.obs
 const reason=!obs?.enabled?'请先开启 OBS 视频流':!obs.encoding?'等待 OBS 编码就绪':
    !assistantVoice.value?'请选择助理音色':[...text].length>120?'最多 120 字':''
 lineSend.disabled=lineBusy||!!item||assistantBusy||!text||!!reason
 lineSend.hidden=!!item
 lineSend.title=reason||'用所选助理音色播到 OBS 视频流（回车）'
 lineStop.hidden=!item
 lineStop.disabled=lineBusy
 lineStop.textContent=item?.state==='playing'?'停止':'取消'
 const note=lineBusy?'提交中':item?speechPhases[item.state]:lineMessage||(text&&reason)||''
 if(lineStatus.textContent!==note)lineStatus.textContent=note
 lineStatus.title=note
 lineStatus.classList.toggle('error',lineFailed&&!item&&!lineBusy)
}
async function sendPetSpeech(){
 speechControls()
 if(composingLine||lineSend.disabled)return
 const text=lineInput.value.trim(),voice_id=assistantVoice.value
 lineNotice()
 lineBusy=true
 speechControls()
 try{
   if(!await flushPreferences())throw new Error('音色尚未保存，请检查后重试')
   if(assistantVoice.value!==voice_id)throw new Error('音色已变化，请重新确认')
   const result=await window.liveAssistantRequest('/speak',{text,voice_id})
   if(!result?.id)throw new Error('无法确认发言状态，请核对视频流')
   lineTicket={id:result.id,state:'queued',at:Date.now(),text}
   if(lineInput.value.trim()===text)lineInput.value=''
   lineInput.focus({preventScroll:true})
 }catch(e){
   lineNotice(e.message,true)
 }finally{
   lineBusy=false
   speechControls()
   syncAssistant()
 }
}
lineInput.oninput=()=>{lineNotice();speechControls()}
lineInput.oncompositionstart=()=>{composingLine=true}
lineInput.oncompositionend=()=>{composingLine=false;speechControls()}
lineInput.onkeydown=e=>{
 if(e.key!=='Enter'||composingLine||e.isComposing||e.keyCode===229)return
 e.preventDefault()
 if(!e.repeat)sendPetSpeech()
}
lineSend.onclick=sendPetSpeech
lineStop.onclick=async()=>{
 const line=pendingLine()
 if(lineBusy||!line)return
 lineBusy=true
 speechControls()
 try{await window.liveAssistantRequest('/speak/stop',{id:line.id})}
 catch(e){lineNotice(e.message,true)}
 finally{lineBusy=false;speechControls();syncAssistant()}
}
function assistantControls(){
 roomOptions()
 const v=assistant, task=v?.active, label=$('#assistantLabel')
 assistantVoice.disabled=assistantBusy||assistantVoice.options.length<2
 assistantVoice.title=task&&!task.obs?'仅用于手动发言，助理仍只记录反馈':task?'切换后下一次合成使用新音色，语音开关保持不变':'选择助理音色'
 if(!assistantBusy&&task?.obs){
   const current=task.voice_id||''
   if(assistantVoice.value!==current)assistantVoice.value=current
 }
 speechControls()
 assistantTab.toggleAttribute('data-active',!!task)
 liveChoices.hidden=!task
 if(task&&!assistantBusy&&!changingFeedback)showChoices(liveChoices,task.feedback||preferences?.feedback||{},task.obs&&task.voice_id)
 if(assistantBusy||changingFeedback)for(const box of liveChoices.querySelectorAll('input'))box.disabled=true
 showWeights()
 const paused=feedbackPaused(task)
 assistantToggle.textContent=task?'停止助理':'启动助理'
 assistantToggle.classList.toggle('stop',!!task)
 assistantToggle.disabled=assistantBusy || (!task&&(!preferences||!v?.ready||!activeRun||!online||pending))
 const remaining=Math.ceil((task?.timer_in_ms??(v?.interval||0)*1000)/1000)
 const waiting=remaining>0?'下次思考 '+remaining+' 秒':'准备思考'
 const note=assistantError || v?.notice || (!v?'正在同步助理状态…':
   task ? (paused?'反馈已暂停':task.pending?(task.timer_turn?'定时思考中':'处理新互动'):v.obs?.playback==='preparing'?'合成语音中':task.display?(task.queued?'展示中，待展示 '+task.queued+' 条':'展示中'):waiting)+
   (task.obs?(v.obs?.enabled===false?' · 视频流已关闭':v.obs?.status==='failed'?' · 编码失败':v.obs?.connected?' · 播放器读取中':v.obs?.encoding?' · 编码中，未检测到播放器':' · 编码启动中')+(!task.voice_id?' · 未选音色':task.feedback?.speak===false?' · 语音已关闭':''):'')+(task.skipped?' · 已跳过 '+task.skipped+' 条较早互动':'') :
   (!v.ready?'模型未就绪':!activeRun?'采集未启动':'待启动'))
 const status=[modelTitle(v),note].filter(Boolean).join(' · ')
 label.title=status
 const detail=document.createElement('span')
 detail.textContent=status
 label.replaceChildren(detail)
 label.classList.toggle('good',!!task&&!assistantError)
 label.classList.toggle('error',!!assistantError)
}
function feedbackEvents(){
 const kinds={animate:'动作',walk:'行走',bubble:'气泡',speak:'语音'}
 return (assistant?.rows||[]).filter(item=>Object.hasOwn(kinds,item.type)).slice(0,maxVisible).map(item=>{
   const name=item.name||config.role[3][0]
   const action=item.label||({wave:'挥手',happy:'开心',idle:'待机'})[item.action]||item.action
   return {kind:item.type,tag:item.manual?'手动':item.instant_join?'迎宾':kinds[item.type],nickname:name.endsWith('助理')?name:name+'助理',
     received_at:item.at,text:['animate','walk'].includes(item.type)?action:
       item.motions?.length?item.label+' · '+item.text:item.text,
     order:'a'+item.order}
 })
}
function renderFeedback(position=null){
 const rows=document.createDocumentFragment()
 for(const event of feedbackEvents())rows.append(recordRow(event))
 if(!rows.childElementCount){
  const row=document.createElement('tr'), cell=row.insertCell()
  cell.colSpan=4
  cell.className='empty'
  cell.textContent='暂无助理反馈'
  rows.append(row)
 }
 $('#feedbackRows').replaceChildren(rows)
 restoreReadingPosition(position)
}
let feedbackPoll
function applyAssistant(v){
 const version=JSON.stringify(v.rows)
 const changed=version!==feedbackVersion
 const combined=filters[0].getAttribute('aria-pressed')==='true'
 const position=(isAssistant()||combined)&&changed ? readingPosition() : null
 assistant=v
 visionStatus()
 readSpeechReceipt(v.obs)
 if(!preferencesVersion||v.preferences_revision&&v.preferences_revision!==preferencesVersion&&!preferenceTask)loadPreferences()
 updateObsState()
 petController?.sync(v)
 feedbackVersion=version
 assistantControls()
 if(isAssistant()&&changed)renderFeedback(position)
 else if(combined&&changed)render('全部',position)
}
async function syncAssistant(path='',body){
 if(assistantBusy || (!path && assistantRead))return
 const token=++assistantRevision
 if(path){assistantBusy=true;assistantError='';assistantControls()}
 else assistantRead=true
 try{
  const v=await window.liveAssistantRequest(path,body)
  if(token!==assistantRevision)return
  if(assistantError==='无法同步助理状态，正在重试。')assistantError=''
  applyAssistant(v)
 }catch(error){
  if(token!==assistantRevision)return
  if(!path)readiness(null)
  assistantError=path?error.message:'无法同步助理状态，正在重试。'
 }finally{
  if(path)assistantBusy=false
  else assistantRead=false
  if(token===assistantRevision){
   assistantControls()
   clearTimeout(feedbackPoll)
   // While visible, sample the active row independently of collection status.
   const starting=['landscape','portrait'].some(view=>assistant?.obs?.[view]?.status==='starting')
   if(!document.hidden&&(starting||pendingLine()||assistant?.active&&window.installLivePet||$('#obsState')&&$('#panel').open||assistantConfirm.open||$('#petTiming')?.open)){
     feedbackPoll=setTimeout(()=>syncAssistant(),pendingLine()?250:assistant?.active?350:1100)
   }
  }
 }
}
function switchRecords(button,persist=true){
 const before=$('.filters [aria-pressed=true]')
 if(before===button)return
 positions[before.textContent]=readingPosition()
 const position=positions[button.textContent]||null
 const show=button===assistantTab
 if(persist)remember({tab:tabKeys[filters.indexOf(button)]})
 filters.forEach(b=>b.setAttribute('aria-pressed',String(b===button)))
 $('#interactionTable').hidden=show
 $('#feedbackTable').hidden=!show
 eventList.setAttribute('aria-label',show?'助理反馈':'互动明细')
 if(!show){
  $('#feedbackRows').replaceChildren()
  return render(button.textContent,position)
 }
 $('#eventRows').replaceChildren()
 assistantError=''
 assistantControls()
 renderFeedback(position)
 syncAssistant()
}
assistantToggle.onclick=()=>{
 if(assistantToggle.disabled)return
 if(assistant?.active)return syncAssistant('/stop',{id:assistant.active.id})
 confirmAssistant(false)
}
function confirmAssistant(automatic,finishRoom=false){
 const [name,instructions]=config.role[3]
 const role='你叫'+name+'。\n'+instructions
 const room=$('#room').value
 const active=automatic&&assistant.active
 assistantDraft={revision:assistant.revision,provider:assistant.provider,model:assistant.model,run_id:activeRun,role,
   ...(automatic?{automatic:true,room,finishRoom,locked:!!active}:{})}
 $('#assistantConfirmTitle').textContent=automatic?'自动开启助理':'启动助理'
 $('#assistantConsent button[type=submit]').textContent=automatic?'确认开启':'确认启动'
 $('#autoAssistantScope').hidden=!automatic
 $('#autoAssistantScope').textContent=automatic?'房间 '+room+' 每次开始采集时自动开启助理，服务重启后仍生效。'+(active?'本次助理继续运行。':activeRun?'确认后立即开启。':''):''
 $('#assistantTarget').textContent=modelTitle(assistant)
 $('#visionConsent').textContent=preferences.vision?.enabled&&room===preferences.room_id?
   (preferences.vision.observer?visionText('截图由 {0} 独立识别，主聊天只接收文字描述。',preferences.vision.observer.provider+' · '+preferences.vision.observer.model):
    visionText('视觉感知已开启，符合条件的推理还会发送一张截图。')):''
 $('#assistantObs').checked=!!preferences.obs&&assistant.obs?.supported!==false
 $('#assistantObs').disabled=!!active||assistant.obs?.supported===false
 preferVoice=preferences.feedback.speak
 showChoices(startChoices,preferences.feedback,$('#assistantObs').checked&&assistantVoice.value,!!active)
 assistantConfirm.showModal()
 $('#assistantDismiss').focus()
}
function updateStartOptions(){
 const output=$('#assistantObs').checked
 showChoices(startChoices,{...choices(startChoices),speak:preferVoice},output&&assistantVoice.value)
}
function saveStartOptions(){
 if(assistantDraft?.automatic)return
 remember({obs:$('#assistantObs').checked,feedback:{...choices(startChoices),speak:preferVoice}})
}
$('#assistantObs').onchange=()=>{updateStartOptions();saveStartOptions()}
$('#assistantDismiss').onclick=()=>assistantConfirm.close()
assistantConfirm.onclose=()=>{
 if(assistantConfirm.open)return
 if(assistantDraft?.automatic&&newRoom)newRoom.assistant=false
 assistantDraft=null
 roomOptions()
}
$('#assistantConsent').onsubmit=async e=>{
 e.preventDefault()
 const draft=assistantDraft
 const output=$('#assistantObs').checked?{obs:true,voice_id:assistantVoice.value||null}:{}
 const feedback=choices(startChoices)
 assistantDraft=null
 assistantConfirm.close()
 if(draft?.automatic){
   if(!await flushPreferences()||draft.room!==$('#room').value||draft.revision!==assistant?.revision){
     $('#roomSaveError').textContent='房间或模型状态已变化，请重新确认。'
     roomOptions()
     return
   }
   const settings={room_id:draft.room,auto_assistant:true,model_revision:draft.revision}
   if(!draft.locked)Object.assign(settings,{obs:!!output.obs,feedback:{...feedback,speak:preferVoice}})
   if(draft.finishRoom&&newRoom)settings.auto_collect=newRoom.collect
   if(await saveRoomOption(settings)){
     newRoom=null
     roomOptions()
     if(draft.finishRoom)roomDialog.close()
     syncAssistant()
   }
   return
 }
 if(!draft||assistantBusy||!await flushPreferences()||draft.run_id!==activeRun||draft.revision!==assistant?.revision){
  assistantError='设置或采集状态已变化，请重新确认。'
  assistantControls()
  return
 }
 syncAssistant('/start',{...draft,...output,feedback,preferences_revision:preferencesVersion,consent:true})
}

// Follow new messages only when the reader is at the top. Otherwise preserve
// the first visible row across an update or a change in table width.
function readingPosition(){
 if(!eventList.scrollTop)return null
 const top=headerBottom()
 for(const row of currentRows().rows){
  const rect=row.getBoundingClientRect()
  if(rect.bottom>top)return {order:row.dataset.order,offset:rect.top-top}
 }
 return null
}
function restoreReadingPosition(position){
 if(!position){eventList.scrollTop=0;return}
 const row=[...currentRows().rows].find(el=>el.dataset.order===position.order)
 if(!row){eventList.scrollTop=eventList.scrollHeight;return}
 const top=headerBottom()
 eventList.scrollTop+=row.getBoundingClientRect().top-top-position.offset
}
function sizeEventList(expanded){
 const position=readingPosition()
 if(!expanded)eventDialog.close()
 const parent=expanded ? eventDialog : $('.left')
 if(logSection.parentElement!==parent)parent.append(logSection)
 expandEvents.innerHTML=expanded ? icon('close')+'收起明细' : icon('expand')+'展开明细'
 expandEvents.setAttribute('aria-expanded',String(expanded))
 if(expanded)eventDialog.showModal()
 restoreReadingPosition(position)
 expandEvents.focus({preventScroll:true})
}
expandEvents.onclick=()=>sizeEventList(!eventDialog.open)
eventDialog.oncancel=e=>{e.preventDefault();sizeEventList(false)}
eventDialog.onclose=()=>{
 if(!eventDialog.open&&logSection.parentElement===eventDialog)sizeEventList(false)
}

// Each kind has its own history. Merge assistant rows only for display.
// Actor-generated feedback never enters the collector or the model window.
const maxVisible = 50
let records=[]
const audienceKinds={join:'进场',chat:'聊天',gift:'礼物'}
const tabKeys=['all',...Object.keys(audienceKinds),'assistant']
const filters=[...root.querySelectorAll('.filters button')]
const stamp = ms=>new Date(ms).toLocaleTimeString('zh-CN',{hour12:false})
let emptyReason='暂无互动记录'
function renderMessage(cell,{text,icons}){
 // Untrusted text always stays text. Only the observer's bounded, local
 // WebP previews replace the corresponding label. Never load a remote URL.
 let offset=0
 for(const {start,length,webp} of icons||[]){
   if(!Number.isInteger(start)||!Number.isInteger(length)||start<offset||length<1||start+length>text.length||
      typeof webp!=='string'||webp.length>2304||!/^UklGR[A-Za-z0-9+/]+=*$/u.test(webp))continue
   if(start>offset)cell.append(text.slice(offset,start))
   const img=document.createElement('img')
   const label=text.slice(start,start+length)
   img.className='inline-icon'
   img.title=img.alt=label
   img.onerror=()=>img.replaceWith(label)
   img.src='data:image/webp;base64,'+webp
   cell.append(img)
   offset=start+length
 }
 if(offset<text.length)cell.append(text.slice(offset))
}
function recordRow(event){
 const row=document.createElement('tr')
 row.className=event.tag?'event feedback':'event'
 row.dataset.order=String(event.order)
 row.innerHTML='<td><time></time></td><td><span class="tag"></span></td><td><b dir="auto"></b></td><td class="message" dir="auto"></td>'
 row.querySelector('time').textContent=stamp(event.received_at)
 const tag=row.querySelector('.tag')
 tag.textContent=event.tag||audienceKinds[event.kind]
 tag.classList.add(event.kind)
 const author=row.querySelector('b')
 const visitor=event.visitor
 author.textContent=visitor?.alias||event.nickname||'—'
 if(visitor?.id){
   const link=document.createElement('button')
   link.type='button'
   link.className='visitor-link'
   link.title=(visitor.alias?event.nickname+' · ':'')+'编辑访客'
   author.replaceWith(link)
   link.append(author)
   for(const [key,label] of [['is_host','主播'],['ignored','已忽略']]){
     if(!visitor[key])continue
     const mark=document.createElement('small')
     mark.textContent=label
     mark.className=key
     link.append(mark)
   }
   link.onclick=()=>{
     if(eventDialog.open)sizeEventList(false)
     document.getElementById('visitorsTab')?.click()
     document.getElementById('visitors')?.openVisitor?.(visitor.id)
   }
 }
 const message=row.querySelector('.message')
 if(event.kind==='join')message.textContent='进入了直播间'
 else if(event.text?.trim())renderMessage(message,event)
 else{
  message.classList.add('missing')
  message.textContent='未收到发言正文'
 }
 return row
}
function render(filter='全部',position=null){
 filters.forEach(b=>b.setAttribute('aria-pressed',b.textContent===filter))
 const rows=document.createDocumentFragment()
 const kind=Object.keys(audienceKinds).find(key=>audienceKinds[key]===filter)
 const visible=records.filter(event=>!kind||event.kind===kind).slice(-maxVisible).reverse()
 if(!kind&&assistant?.rows?.length){
  visible.push(...feedbackEvents())
  visible.sort((a,b)=>b.received_at-a.received_at)
 }
 for(const item of visible.slice(0,maxVisible))rows.append(recordRow(item))
 if(!rows.childElementCount){
  const row=document.createElement('tr')
  const empty=row.insertCell()
  empty.colSpan=4
  empty.className='empty'
  empty.textContent=records.length ? '暂无'+filter+'记录' : emptyReason
  if(records.length){
   const all=document.createElement('button')
   all.type='button'
   all.textContent='查看全部 '+Math.min(records.length+(assistant?.rows?.length||0),maxVisible)+' 条'
   all.onclick=()=>{switchRecords(filters[0]);filters[0].focus()}
   empty.append(all)
  }
  rows.append(row)
 }
 $('#eventRows').replaceChildren(rows)
 restoreReadingPosition(position)
}
filters.forEach(b=>b.onclick=()=>switchRecords(b))
render()
let activeRun = null
let activePhase = ''
let checkedRoom = ''
let checkedSession = ''
let pending = false
let online = false
let revision = 0
let poll
let lastEventKey = ''
let firstSync = true,roomChecking=false
function state(id,text,ok,detail='',error=false){
 const label=$(id)
 if(id==='#live'){
   $('#audience').hidden=true
   $('#roomDetail').textContent=error||detail&&!ok?detail:''
   $('#roomDetail').toggleAttribute('data-error',!!error)
 }
 label.textContent=text
 label.classList.toggle('good',ok)
 label.toggleAttribute('data-error',error)
 if(detail){
   label.title=detail
   label.setAttribute('aria-label',text+'。'+detail)
   label.tabIndex=0
 }else{
   label.removeAttribute('title')
   label.removeAttribute('aria-label')
   label.removeAttribute('tabindex')
 }
}
function showViewers(n){
 $('#viewerCount').textContent=Number.isSafeInteger(n)&&n>=0?n.toLocaleString('zh-CN')+' 人在线':'观众 —'
 $('#audience').hidden=false
}
function clearRoom(){
 checkedRoom=checkedSession=''
  roomChecking=roomHeld=roomStarting=false
 state('#live',$('#room').value?'待检测':'未配置房间',false)
}
function roomStatus(result){
 if(!result||activeRun||result.room_id!==$('#room').value)return
  roomStarting=!!result.starting
  roomHeld=!!result.auto_collect_held
  roomChecking=!!result.checking||roomStarting
 const live=result.status==='live'
 checkedSession=result.session_id||''
 checkedRoom=!roomStarting&&!result.paused&&result.source&&live&&checkedSession&&result.capabilities?.length?result.room_id:''
 const detail=result.detail||''
 if(result.paused&&['需要登录','需要验证'].includes($('#live').textContent))return
 const label={live:'直播中',offline:'未开播',ended:'已下播',unknown:'状态未知'}[result.status]||'状态未知'
 const text=/登录/.test(detail)?'需要登录':/验证/.test(detail)?'需要验证':
   /限制了查询频率/.test(detail)?'查询受限':roomChecking&&!result.checked_at?'检测中…':label
 const error=!!detail&&(result.status==='unknown'||(live&&!checkedRoom))
 state('#live',text,live,detail,error)
 if(live)showViewers(result.viewer_count)
}
function controls(){
  roomOptions()
 const running = !!activeRun
 const phaseLabel = activePhase==='receiving' ? '采集中' : '等待新互动'
 $('#room').disabled = pending || running
 $('#check').disabled = pending || running || roomChecking || !$('#room').value || !$('#room').validity.valid
 $('#toggle').disabled = pending || (!running && (!online || checkedRoom !== $('#room').value || !checkedRoom))
 $('#toggle').classList.toggle('stop',running)
 $('#toggle').innerHTML = running ? icon('stop')+'停止采集' : icon('play')+(roomStarting?'连接中…':'启动采集')
 state('#liveStatus',online ? (running ? phaseLabel : '采集已停止') : '采集状态未知',online && running && activePhase==='receiving')
}
async function request(action,body){
 const waitForPage = action==='check' || action==='start'
 const options = {cache:'no-store',signal:AbortSignal.timeout(waitForPage ? 50000 : 6000)}
 if(body) Object.assign(options,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)})
 const response = await fetch('/api/collection/'+action,options)
 if(!response.ok){
  const error = await response.json().catch(()=>null)
  throw new Error(error?.detail || '采集请求失败，请重试')
 }
 return response.json()
}
function syncRun(run){
 const previous = activeRun
 const loginRequired = run?.browser && run.stopped_at != null && run.stop_reason === 'login_required'
  // Display the server's stop reason without initiating another lookup.
 if(firstSync && loginRequired && !$('#room').value)$('#room').value=run.room_id
 firstSync=false
 activeRun = run && run.stopped_at === null ? run.run_id : null
 activePhase = activeRun ? run.phase || (run.event_count ? 'receiving' : 'waiting') : ''
  if(activeRun){
   roomStarting=roomHeld=false
  $('#room').value = run.room_id
  state('#live','直播中',true)
  showViewers(run.viewer_count??run.page?.viewer_count)
 }
 if(!activeRun && (previous || (run?.room_id === $('#room').value && run.run_id !== lastEventKey.split('/')[0]))){
  checkedRoom=checkedSession=''
  const reason = run?.stop_reason
  const status={ended:'已下播',changed:'场次已变更',blocked:'需要验证',login_required:'需要登录',
    disconnected:'已断开',invalid:'数据异常',visitors:'访客记录异常',limit:'已达上限',manual:'待检测'}[reason]||'待检测'
  let detail = {
   ended:'直播已结束，采集已停止。',
   changed:'页面房间或场次已变更，采集已停止。请重新检测。',
   blocked:'后台直播页要求验证，采集已停止。',
   login_required:'后台直播页要求登录，访客采集已停止。恢复访问后请重新检测。',
   disconnected:'数据源已断开，采集已停止。请检查连接并重新检测。',
   invalid:'收到不符合授权范围或场次的事件，已停止采集。',
    visitors:'访客记录保存失败，采集已停止。请检查数据目录和磁盘空间。',
   limit:'本轮已达到事件上限，采集已停止。',
    manual:'采集已停止。可手动重新启动。'
  }[reason] || '请重新检测房间。'
  if(loginRequired && run.last_received_at){
   detail+=' 最近收到互动 '+stamp(run.last_received_at)+'。'
  }
  if(run?.gap_since){
   detail+=' 最后联系时间 '+new Date(run.gap_since).toLocaleTimeString('zh-CN',{hour12:false})+'，之后的数据可能缺失。'
  }
  state('#live',status,false,detail,!['manual','ended'].includes(reason))
 }
 const visible = run?.room_id === $('#room').value ? run : null
 const incoming=activeRun && Array.isArray(visible?.events)
  ? visible.events.filter(event=>Object.hasOwn(audienceKinds,event.kind))
     .map((event,i,list)=>({...event,order:event.order??(visible.event_count-list.length+i+1)}))
  : []
 const key=visible ? [visible.run_id,visible.event_count,visible.last_received_at,visible.stopped_at,activePhase].join('/') : ''
 // The visible window can update while its size and the total stay unchanged.
 if(key===lastEventKey && incoming.length===records.length && incoming.every((item,index)=>{
  const old=records[index]
  return old.order===item.order && old.received_at===item.received_at && old.kind===item.kind &&
         old.nickname===item.nickname && old.text===item.text && JSON.stringify(old.visitor)===JSON.stringify(item.visitor) &&
         JSON.stringify(old.icons)===JSON.stringify(item.icons)
 }))return
 if(previous!==activeRun){
  for(const key of Object.keys(positions))delete positions[key]
  ++assistantRevision
  clearTimeout(feedbackPoll)
  assistant=null
  petController?.sync(null)
  assistantError=''
  feedbackVersion=''
  assistantControls()
  if(isAssistant())renderFeedback()
  else $('#feedbackRows').replaceChildren()
 }
 const position=previous && previous===activeRun && !isAssistant() ? readingPosition() : null
 records=incoming
 emptyReason='暂无互动记录'
 if(activeRun && visible){
  emptyReason=visible.event_count ? '正在同步互动记录。' : '正在等待新的互动。'
 }else if(visible?.stopped_at){
  const stopped=loginRequired ? '直播页要求登录，采集已停止' : '采集已停止'
  emptyReason=stopped+(visible.event_count ? '，本轮互动内容已清空。' : '，本轮未收到互动。')
 }
 if(!isAssistant())render($('.filters [aria-pressed=true]').textContent,position)
 else if(!activeRun)$('#eventRows').replaceChildren()
 lastEventKey = key
}
function schedule(){
 clearTimeout(poll)
 poll = setTimeout(()=>update('status'),online&&(activeRun||roomChecking||$('#roomDialog').open)?900:4000)
}
async function update(action,body){
 clearTimeout(poll)
 const token = ++revision
 pending = action !== 'status'
 if(pending){
  if(action==='check'){
   checkedRoom=checkedSession=''
   state('#live','检测中…',false)
  }
  if(action==='start'){
   state('#live','连接中…',false)
  }
  if(action==='stop')state('#live','停止中…',false)
  controls()
 }
 try{
  const result = await request(action,body)
  if(token !== revision) return
  online = true
  if(action === 'check'){
   roomStatus(result)
  }else{
   syncRun(result)
   const target=$('#room').value
   if(!activeRun&&target&&preferences?.room_id===target&&!Object.hasOwn(pendingChanges,'room_id')){
     const snapshot=await request('room')
     if(token!==revision||target!==$('#room').value)return
     if(snapshot?.room_id===target)roomStatus(snapshot)
     else if(!result||result.room_id!==target)clearRoom()
   }else if(!activeRun&&!target)clearRoom()
  }
 }catch(error){
  if(token !== revision) return
  online = false
  roomChecking=false
  if(!activeRun)checkedRoom=checkedSession=''
  const detail=error.name==='Error'?error.message:'服务连接中断，正在重试。请核实采集状态。'
  const label=/登录/.test(detail)?'需要登录':/验证/.test(detail)?'需要验证':
   {check:'检测失败',start:'连接失败',stop:'停止失败',status:'状态未知'}[action]
  state('#live',label,false,detail,true)
 }finally{
  if(token===revision){
   pending=false
   controls()
   if(window.liveAssistantRequest)syncAssistant()
   schedule()
  }
 }
}
const roomDialog=$('#roomDialog')
const timed=$('#roomCheckEnabled'),seconds=$('#roomCheckSeconds')
const autoCollect=$('#autoCollect'),autoAssistant=$('#autoAssistant')
function roomOptions(){
 if(!$('#roomDialog').open)return
 const id=$('#room').value
 const valid=!!preferences&&!!id&&$('#room').validity.valid
 const cfg=preferences||{}
 timed.checked=monitorAvailable && cfg.room_check_enabled!==false
 timed.disabled=!preferences||!monitorAvailable
 seconds.disabled=!timed.checked||timed.disabled
 if(root.activeElement!==seconds)seconds.value=String(cfg.room_check_seconds??60)
 autoCollect.checked=!!(valid&&(newRoom?.collect??cfg.auto_collect))
 autoCollect.disabled=!valid
 autoAssistant.checked=!!(valid&&(newRoom?.assistant??cfg.auto_assistant))
 autoAssistant.disabled=!valid||(!autoAssistant.checked&&!assistant?.ready)
 const collectState=roomStarting?'正在连接':activeRun?'采集中':newRoom?.collect?'待保存':
   autoCollect.checked?(roomHeld?'本场已停止':timed.checked?'开播后启动':'手动检测后启动'):''
 const helperState=!valid?'':newRoom?.assistant?'待确认':!assistant?.ready?'模型未就绪':
   assistant.active?'运行中':autoAssistant.checked?(activeRun?'本场未启动':'采集后启动'):''
 $('#autoCollectState').textContent=collectState
 $('#autoAssistantState').textContent=helperState
 $('#autoAssistantState').title=assistant?.ready?modelTitle(assistant):assistant?.hint||''
 timed.title=monitorAvailable?'':'服务器已停用定时检查'
}
async function saveRoomOption(change){
 const saved=await remember(change)
 roomOptions()
 if(saved&&!pending)update('status')
 return saved
}
timed.onchange=()=>saveRoomOption({room_check_enabled:timed.checked})
seconds.onchange=()=>{
 if(seconds.reportValidity())saveRoomOption({room_check_seconds:seconds.valueAsNumber})
}
autoCollect.onchange=()=>{
 if(newRoom){newRoom.collect=autoCollect.checked;roomOptions();return}
 saveRoomOption({room_id:$('#room').value,auto_collect:autoCollect.checked})
}
autoAssistant.onchange=()=>{
 if(newRoom){newRoom.assistant=autoAssistant.checked;roomOptions();return}
 if(!autoAssistant.checked)return saveRoomOption({auto_assistant:false})
 if(assistant?.ready)confirmAssistant(true)
 roomOptions()
}
$('#roomSettings').onclick=()=>{
 roomDialog.showModal()
 roomOptions()
 if(!$('#room').disabled)$('#room').focus()
}
$('#room').oninput=()=>{
 const room=$('#room').value
 clearRoom()
 // Never arm a partial room number. Only the completed form may grant a
 // different room permission to subscribe or send interactions to a model.
 if(/^[0-9]{0,24}$/.test(room)){
    if(room&&room!==preferences?.room_id)newRoom??={collect:true,assistant:!!assistant?.ready}
    if(!room)newRoom=null
    remember({room_id:room},550)
 }
 syncRun(null)
 controls()
}
$('#room').onchange=()=>flushPreferences()
async function closeRoom(){
 if(!$('#roomForm').reportValidity())return
 if(!await flushPreferences()){
   $('#roomSaveError').textContent=preferenceError.textContent||'房间保存失败'
   return
 }
 if(newRoom&&$('#room').value){
   if(newRoom.assistant&&assistant?.ready)return confirmAssistant(true,true)
   if(!await saveRoomOption({room_id:$('#room').value,auto_collect:newRoom.collect}))return
 }
 roomDialog.close()
}
$('#roomForm').onsubmit=e=>{e.preventDefault();closeRoom()}
$('#roomClose').onclick=()=>roomDialog.close()
roomDialog.onclose=()=>{
 newRoom=null
 if(!$('#room').validity.valid)$('#room').value=preferences?.room_id||''
 flushPreferences().then(()=>{if(!pending)update('status')})
}
$('#check').onclick=async()=>{
 if(!activeRun&&!pending&&!roomChecking&&$('#room').value&&$('#roomForm').reportValidity()&&await flushPreferences())
   update('check',{room_id:$('#room').value,check_details:true})
}
$('#toggle').onclick=()=>{
 if(pending)return
 if(activeRun)update('stop',{run_id:activeRun})
 else if(checkedRoom)update('start',{room_id:checkedRoom,session_id:checkedSession})
}
controls()
update('status')
document.addEventListener('visibilitychange',()=>{
 if(!document.hidden&&window.liveAssistantRequest)syncAssistant()
})
root.addEventListener('model-state-changed',()=>{if(window.liveAssistantRequest)syncAssistant()})
const panel=$('#panel')
let defaultRole=['小满','']
$('#nameText').textContent=defaultRole[0]
const config={
 role:['角色设定','<label>助理名称<input required maxlength="16" placeholder="输入助理名称"></label><label>角色提示词<textarea required maxlength="1980" placeholder="输入角色设定"></textarea></label><div id="roleError" role="alert"></div>','#nameText',defaultRole],
 obs:['OBS 媒体源',`<div id="obsViews" role="group" aria-label="选择输出画布">
<button type="button" data-view="landscape" aria-pressed="true" disabled>横屏</button>
<button type="button" data-view="portrait" aria-pressed="false" disabled>竖屏</button>
<label class="obs-name">流名称<input id="obsStreamId" type="text" spellcheck="false" autocapitalize="none" autocomplete="off" maxlength="32" pattern="[a-z][a-z0-9_\\-]{0,31}" required title="以小写字母开头，限 1 至 32 个小写字母、数字、连字符或下划线" disabled></label>
</div>
<div id="obsBar"><label id="obsPower" title="切换后立即保存，服务重启后保留"><input type="checkbox" role="switch" id="obsEnabled" disabled>视频流</label>
<div class="obsAddress" id="obsSrtAddress" hidden><label for="obsSrtUrl">SRT</label>
<input id="obsSrtUrl" readonly spellcheck="false" aria-label="SRT 媒体源地址" title="OBS 媒体源 · 输入格式 mpegts"><button type="button" id="obsSrtCopy" aria-label="复制 SRT 地址">复制地址</button>
</div><div id="obsSrtState" role="status" hidden></div>
<div class="obsAddress" id="obsAddress"><label for="obsUrl">HLS</label>
<input id="obsUrl" readonly spellcheck="false" aria-label="HLS 媒体源地址"><button type="button" id="obsCopy" aria-label="复制 HLS 地址">复制地址</button>
</div><div id="obsState" role="status">读取媒体源状态…</div></div>
<span id="obsCopyNote" role="status"></span>
<div id="obsEditor">
 <div>
  <div id="obsHeading">直播画布<span id="obsReadout">正在读取布局…</span></div>
  <div id="obsWell">
   <div id="obsCanvas"><div id="obsWalkBox" role="group" tabindex="-1" aria-label="行走范围，方向键移动边框，按住 Shift 每次移动 10 像素" hidden>
     <i data-handle="nw"></i><i data-handle="ne"></i><i data-handle="sw"></i><i data-handle="se"></i>
   </div><div id="obsPet" tabindex="0" role="group" aria-label="宠物位置，方向键微调，按住 Shift 每次移动 10 像素">
    <div id="obsPetArt"></div><i data-handle="nw"></i><i data-handle="ne"></i><i data-handle="sw"></i><i data-handle="se"></i>
   </div>
   <div id="obsFixedText"></div>
   <div id="obsCapOutline" role="group" tabindex="0" aria-label="字幕位置，拖动移位，拖角缩放，方向键微调" hidden>
     <i data-handle="nw"></i><i data-handle="ne"></i><i data-handle="sw"></i><i data-handle="se"></i>
   </div></div>
  </div>
  <div id="obsHint">
  <label><input type="checkbox" id="obsKeyPreview">显示原始底色</label><span id="obsCapHint" role="status"></span></div>
 </div>
 <fieldset id="obsControls" disabled>
  <div class="row" id="obsModes" role="group" aria-label="编辑对象">
   <button type="button" id="obsModeLayout" aria-pressed="true">画布设置</button>
   <button type="button" id="obsModeWalk" aria-pressed="false">行走范围</button>
   <button type="button" id="obsModeCaptions" aria-pressed="false">固定字幕</button>
  </div>
  <fieldset class="obs-pane" id="obsCaptionPage" hidden disabled>${window.liveCaptionFields||''}</fieldset>
  <fieldset class="obs-pane" id="obsLayoutPage">
  <label>画布分辨率<select id="obsPreset">
   <option value="1920x1080">横屏 · 1920 × 1080</option><option value="1080x1920">竖屏 · 1080 × 1920</option>
   <option value="1280x720">横屏 · 1280 × 720</option><option value="720x1280">竖屏 · 720 × 1280</option>
   <option value="1080x1080">方形 · 1080 × 1080</option><option value="">自定义</option>
  </select></label>
  <div class="row"><label>宽度 (px)<input id="obsWidth" type="number" min="240" max="1920" step="2" required></label>
   <label>高度 (px)<input id="obsHeight" type="number" min="240" max="1920" step="2" required></label></div>
  <label id="obsSizeCaption">宠物尺寸 (px)<input id="obsSize" type="number" min="48" required></label>
  <input aria-label="宠物尺寸" id="obsScale" type="range" min="48">
  <div class="row"><label>左侧 X (px)<input id="obsX" type="number" min="0" required></label>
   <label>顶部 Y (px)<input id="obsY" type="number" min="0" required></label></div>
  <div id="obsOutput">
   <label>输出帧率<select id="obsFps" required></select></label>
   <label>媒体源底色<select id="obsColor"><option value="green">绿幕</option><option value="blue">蓝幕</option></select></label>
  </div>
  <div class="row"><button id="obsCenter" type="button">居中</button><button type="button" id="obsReset">恢复默认</button></div>
  </fieldset>
  <fieldset class="obs-pane" id="obsWalkPage" hidden disabled>
   <div class="row"><label class="walk-option"><input type="checkbox" id="obsAllowWalk">允许行走</label>
    <label class="walk-option" title="助理关闭时自行走动，启动助理后由它决定"><input type="checkbox" id="obsFreeWalk">自由行走</label></div>
   <fieldset id="obsWalkFields" class="obs-pane" disabled>
    <div class="row"><label>左侧 X (px)<input type="number" id="walkX" min="0" required></label>
     <label>顶部 Y (px)<input type="number" id="walkY" min="0" required></label></div>
    <div class="row"><label>范围宽度 (px)<input type="number" id="walkWidth" min="1" required></label>
     <label>范围高度 (px)<input type="number" id="walkHeight" min="1" required></label></div>
    <p class="walk-note" id="obsWalkInfo"></p>
    <div class="row"><button type="button" id="obsFullArea">整个画布</button><button type="button" id="obsTryWalk">试走</button></div>
   </fieldset>
  </fieldset>
 </fieldset>
</div>
<div id="obsStatusNote"></div>
<div id="obsError" role="alert"></div>`],
}
const playbackNote={idle:'等待反馈',muted:'仅展示文字',offline:'上次发言时编码器未就绪',preparing:'合成语音中',busy:'语音引擎忙，已跳过',offered:'等待编码',starting:'准备语音',playing:'语音编码中',ended:'语音已送入编码器',cancelled:'语音已取消',failed:'语音处理失败',unknown:'语音已中断'}
function readiness(value){
 const model=$('[data-open=model]'),obs=$('[data-open=obs]')
 const source=value?.obs
 const ready=source?.supported!==false&&source?.status==='running'&&source?.encoding===true
 model.toggleAttribute('data-online',!!value?.ready)
 model.title=!value?'模型状态未知':value.ready?'已就绪 · '+modelTitle(value):value.hint||'模型未就绪'
 obs.toggleAttribute('data-online',!!ready)
 obs.title=ready?(source.connected?'编码就绪 · 播放器正在读取':'编码就绪 · 未检测到播放器'):
   source?.enabled===false?'视频流已关闭':source?.status==='failed'?'编码失败':source?.status==='starting'?'编码启动中':'媒体源尚未就绪'
 for(const item of [model,obs])item.setAttribute('aria-label',item.textContent+'，'+item.title)
}
function updateObsState(){
 readiness(assistant)
 const mixer=assistant?.obs
 streamPreview?.update(mixer,assistant?.canvas,assistant?.portrait_canvas)
 const view=$('#obsViews [aria-pressed=true]')?.dataset.view||'landscape'
 const source=mixer?.[view]?{...mixer,...mixer[view]}:mixer
 const online=source?.hls_connected??!!source?.connected
 const status=$('#obsState')
 if(status){
  for(const button of root.querySelectorAll('#obsViews [data-view]')){
    const state=mixer?.[button.dataset.view]?.status||'off'
    button.dataset.state=state
    button.title=({off:'视频流已关闭',starting:'正在启动',running:'正在编码',failed:'编码失败'})[state]||''
  }
  // Never copy the previous route while a rename is being saved.
  const confirmed=!!source&&source.supported!==false&&(source.stream_id
    ?$('#obsStreamId').value===source.stream_id
    :view==='landscape')
  const address=confirmed?location.origin+(source.url||'/stream.m3u8'):''
  $('#obsCopy').disabled=!confirmed
  if($('#obsUrl').value!==address)$('#obsUrl').value=address
  const srt=source?.srt
  const link=$('#obsSrtUrl'), indicator=$('#obsSrtState')
  $('#obsSrtAddress').hidden=indicator.hidden=!srt||srt.status==='disabled'
  if(srt){
    const url=confirmed?srt.url||'':''
   if(link.value!==url)link.value=url
   $('#obsSrtCopy').disabled=!url
   const labels={off:'视频流已关闭',starting:'正在启动',listening:'等待 OBS 连接',connected:'OBS 已连接',
    bind_failed:'UDP 端口不可用',unavailable:'请配置内网地址',failed:'SRT 输出异常'}
   indicator.textContent=labels[srt.status]||'等待连接'
   indicator.toggleAttribute('data-online',!!srt.connected)
   indicator.toggleAttribute('data-error',['bind_failed','unavailable','failed'].includes(srt.status))
  }
  const power=$('#obsEnabled')
  if(power&&!power.disabled&&typeof source?.enabled==='boolean')power.checked=source.enabled
  status.toggleAttribute('data-online',!!source?.encoding)
  status.toggleAttribute('data-error',source?.supported===false||source?.status==='failed')
  const message=source?.supported===false?'当前服务器不支持 HLS':
    source?.enabled===false?'视频流已关闭':
    source?.status==='failed'?'编码失败，正在自动重试':
    source?.status==='starting'?'媒体源启动中':online?'播放器正在读取':
    source?.status==='running'?'正在编码 · 未检测到播放器':'等待播放器读取'
  status.textContent=!assistant?'读取媒体源状态…':message
  const active=assistant?.active
  const statusNote=$('#obsStatusNote')
  if(statusNote){
    const row=active?.display&&assistant.rows?.[0]
    const cue=feedbackPaused(active)?'反馈已暂停':row?.type==='walk'?'行走':row?.type==='animate'?'动作 · '+(row.label||row.action):row?.type==='bubble'?'显示气泡':row?.type==='speak'?'语音反馈':'待机'
    const voice=!active?.voice_id?'未选音色，当前静音':active.feedback?.speak===false?'已关闭语音':
      ['preparing','playing','starting','failed','busy','unknown','offline'].includes(source?.playback)?playbackNote[source.playback]:'语音已开启'
    const manual=source?.manual_action
    const pose=manual?[...$('.actions').children].find(b=>b.dataset.action===manual)?.textContent:null
    const operator=speechPhases[source?.manual_speech?.state]
    statusNote.textContent=source?.encoding?(operator?'手动发言 · '+operator:pose?'手动动作 · '+pose:source.walking&&row?.type!=='walk'?'自由行走':active?.obs?(row?.motions?.length&&row.type!=='animate'?row.label+' · ':'')+cue+' · '+voice:'宠物待机 · 静音'):''
  }
 }
 if(assistantConfirm.open)updateStartOptions()
}

let canvasEditor
function setupObsPanel(){
 const input=$('#obsUrl'), note=$('#obsCopyNote')
 if(['localhost','127.0.0.1','[::1]','0.0.0.0'].includes(location.hostname))input.title='当前地址仅适用于本机'
 function copyAddress(field,kind){
   return async()=>{
     if(!field.value)return
     let ok=false
     try{await navigator.clipboard.writeText(field.value);ok=true}
     catch{
       field.focus();field.select()
       try{ok=document.execCommand('copy')}catch{}
     }
     note.textContent=ok?(kind==='SRT'?'已复制 SRT 地址，OBS 输入格式填 mpegts。':'已复制 HLS 地址。'):'地址已选中，请按 Ctrl+C 或 ⌘C 复制。'
   }
 }
 $('#obsCopy').onclick=copyAddress(input,'HLS')
 $('#obsSrtCopy').onclick=copyAddress($('#obsSrtUrl'),'SRT')
 updateObsState()
 if(window.liveAssistantRequest)syncAssistant()
 const apply=$('#apply'), error=$('#obsError'), box=$('#obsCanvas'), well=$('#obsWell'), pet=$('#obsPet')
 const width=$('#obsWidth'),height=$('#obsHeight'),size=$('#obsSize'),x=$('#obsX'),y=$('#obsY')
 const scale=$('#obsScale'),preset=$('#obsPreset'),color=$('#obsColor'),fps=$('#obsFps'),readout=$('#obsReadout')
 const art=$('#obsPetArt').attachShadow({mode:'open'})
 const clamp=(v,lo,hi)=>Math.min(hi,Math.max(lo,Math.round(v)))
 let draft,defaults,revision,drag,submitting=false,canvasTimer,canvasTask,savedCanvas
 const views=root.querySelectorAll('#obsViews [data-view]'),streamId=$('#obsStreamId')
 let view='landscape',library
 const captions=window.installCaptionEditor($,box,clamp,draw)
 const snapshotKey=()=>JSON.stringify([draft,captions.values(),streamId.value])
 let captionEditing=false,localIssue=''
 const hint=$('#obsCapHint')
 function showSave(){
   hint.textContent=!captionEditing?'':localIssue?'未保存':canvasTask?'保存中…':snapshotKey()!==savedCanvas?'待保存':captions.values().length?'已保存':''
 }
 const saveCanvas=()=>{
   clearTimeout(canvasTimer)
   if(canvasTask)return canvasTask
   if(localIssue){error.textContent=localIssue;return Promise.resolve(false)}
   if(!draft||snapshotKey()===savedCanvas)return Promise.resolve(true)
   canvasTask=(async()=>{
     try{
       while(snapshotKey()!==savedCanvas){
         if(localIssue){error.textContent=localIssue;return false}
         if((captions.editing()||drag)&&active()&&!submitting)return false
         const [snapshot,lines,name]=structuredClone([draft,captions.values(),streamId.value])
         const area=snapshot.walk_area
         if(area&&area.width===snapshot.size&&area.height===snapshot.size){
           error.textContent='行走范围过小'
           return false
         }
         library=await petController.arrange(snapshot,revision,lines,view,name)
         revision=library.revision
         savedCanvas=JSON.stringify([snapshot,lines,name])
       }
       error.textContent=''
       return true
     }catch(e){
       error.textContent=e.stale?'配置已更新，请重新打开 OBS 面板。':e.message
       if(!active())preferenceFailure(e)
       return false
     }
   })().finally(()=>{canvasTask=null;showSave()})
   showSave()
   return canvasTask
 }
 function queueCanvas(){
    clearTimeout(canvasTimer)
    if(!submitting&&!drag&&!captions.editing()&&!localIssue&&draft&&snapshotKey()!==savedCanvas)
       canvasTimer=setTimeout(saveCanvas,streamId.matches(':focus')?800:captionEditing?560:320)
    showSave()
 }
 const power=$('#obsEnabled')
 power.onchange=async()=>{
   if(!draft||submitting)return
   const enabled=power.checked
   submitting=true
   power.disabled=apply.disabled=$('#close').disabled=true
   error.textContent=''
   try{
     if(canvasTask)await canvasTask
     const savedName=(view==='portrait'?library.portrait:library).stream_id
     if(enabled&&streamId.value!==savedName&&!await saveCanvas()){
       power.checked=false
       return
     }
     clearTimeout(canvasTimer)
     const saved=await petController.setStream(enabled,revision,view)
     library=saved
     revision=saved.revision
     power.checked=(view==='portrait'?saved.portrait:saved).stream_enabled
     if(active()){
       const source=assistant?.obs?.[view]||assistant?.obs
       if(source&&source.enabled!==enabled){
         Object.assign(source,{enabled,status:enabled?'starting':'off',encoding:false,connected:false})
       }
       updateObsState()
     }
   }catch(e){
     power.checked=!enabled
     error.textContent=e.stale?'宠物或布局已更新，请重新打开 OBS 面板。':e.message
   }finally{
     submitting=false
     power.disabled=apply.disabled=$('#close').disabled=false
     queueCanvas()
   }
 }
 const zone=$('#obsWalkBox'),allow=$('#obsAllowWalk')
 const walkFields={x:$('#walkX'),y:$('#walkY'),width:$('#walkWidth'),height:$('#walkHeight')}
 let editing=false,lastArea,trial,asset
 const full=()=>({x:0,y:0,width:draft.width,height:draft.height})
 function suggested(){
   const {width:w,height:h,size:s,x,y}=draft
   const width=Math.min(w,3*s),height=Math.min(h,Math.round(1.5*s))
   return {width,height,x:clamp(x-(width-s)/2,0,w-width),y:clamp(y-(height-s)/2,0,h-height)}
 }
 function moveArea(area){
   const d=draft
   area.width=clamp(area.width,d.size,d.width)
   area.height=clamp(area.height,d.size,d.height)
   // The home square always fits. The editor cannot move a boundary past
   // it, even when the drag is captured outside the preview.
   area.x=clamp(area.x,Math.max(0,d.x+d.size-area.width),Math.min(d.x,d.width-area.width))
   area.y=clamp(area.y,Math.max(0,d.y+d.size-area.height),Math.min(d.y,d.height-area.height))
   return area
 }
 function outputRect(el,rect){
    Object.assign(el.style,{left:rect.x/draft.width*100+'%',top:rect.y/draft.height*100+'%',
        width:(rect.size??rect.width)/draft.width*100+'%',height:(rect.size??rect.height)/draft.height*100+'%'})
 }
 function endTrial(){
    if(!trial)return
    cancelAnimationFrame(trial.frame)
    trial.stop?.()
    trial=null
    $('#obsTryWalk').textContent='试走'
    outputRect(pet,draft)
 }
 function showArea(){
   const a=draft.walk_area,r=draft
   const shown=a||moveArea(lastArea||suggested())
   const enabled=!!a
   allow.checked=enabled
   $('#obsFreeWalk').checked=enabled&&!!r.free_walk
   $('#obsLayoutPage').hidden=$('#obsLayoutPage').disabled=editing||captionEditing
   $('#obsWalkPage').hidden=$('#obsWalkPage').disabled=!editing
   $('#obsModeWalk').toggleAttribute('data-set',enabled)
   $('#obsModeWalk').setAttribute('aria-pressed',editing)
   $('#obsModeLayout').setAttribute('aria-pressed',!editing&&!captionEditing)
   $('#obsWalkFields').disabled=!enabled
   box.toggleAttribute('data-walk-edit',editing)
   pet.tabIndex=editing||captionEditing?-1:0
   zone.hidden=!enabled
   zone.tabIndex=enabled&&editing?0:-1
   zone.toggleAttribute('data-editing',editing&&enabled)
   const limits={
     x:[Math.max(0,r.x+r.size-shown.width),Math.min(r.x,r.width-shown.width)],
     y:[Math.max(0,r.y+r.size-shown.height),Math.min(r.y,r.height-shown.height)],
     width:[r.x+r.size-shown.x,r.width-shown.x],height:[r.y+r.size-shown.y,r.height-shown.y]}
   for(const [key,input] of Object.entries(walkFields)){
      input.min=limits[key][0];input.max=limits[key][1];input.value=shown[key]
   }
   const room=shown.width>r.size||shown.height>r.size
   $('#obsTryWalk').disabled=!room
   $('#obsWalkInfo').textContent=room?'':'范围过小'
   if(enabled)outputRect(zone,a)
 }
 function chooseMode(mode){
   if(!draft)return
   editing=mode==='walk'
   captionEditing=mode==='captions'
   draw()
 }
 $('#obsModeWalk').onclick=()=>chooseMode('walk')
 $('#obsModeLayout').onclick=()=>chooseMode('layout')
 $('#obsModeCaptions').onclick=()=>chooseMode('captions')
 allow.onchange=()=>{
    if(allow.checked)draft.walk_area=moveArea(lastArea||suggested())
    else{lastArea=draft.walk_area;delete draft.walk_area;delete draft.free_walk}
    error.textContent=''
    draw()
 }
 $('#obsFreeWalk').onchange=event=>{
    if(event.target.checked){
       draft.walk_area??=lastArea?moveArea(lastArea):full()
       draft.free_walk=true
    }else delete draft.free_walk
    error.textContent=''
    draw()
 }
 $('#obsFullArea').onclick=()=>{draft.walk_area=full();draw()}
 for(const [key,input] of Object.entries(walkFields)){
    input.onchange=()=>{
       if(draft.walk_area&&Number.isFinite(input.valueAsNumber))
         draft.walk_area[key]=clamp(input.valueAsNumber,Number(input.min),Number(input.max))
       draw()
    }
 }
 $('#obsTryWalk').onclick=async()=>{
   if(trial)return endTrial()
   const button=$('#obsTryWalk')
   if(localIssue){error.textContent=localIssue;return}
   const before=snapshotKey()
   let route
   button.disabled=true
   try{
     if(!await petController.ensureAtlas(asset.id))throw new Error('无法加载动作，请重试。')
     if(captions.values().some(v=>v.enabled))route=await petController.previewWalk(draft,captions.values())
     if(!active()||!editing||snapshotKey()!==before)return
   }catch(e){error.textContent=e.message;return}
   finally{button.disabled=false}
   const a=draft.walk_area
   if(!a)return
   const {x,y,size}=draft
   const far=(p,start,length)=>p-start<(length-size)/2?start+length-size:start
   const home=[x,y],target=route?.points.at(-1)||[far(x,a.x,a.width),far(y,a.y,a.height)]
   const reverse=route?[...route.points].reverse():null
   const start=performance.now()
   const duration=route?.duration_ms??clamp(Math.hypot(target[0]-x,target[1]-y)*950/size,600,8000)
   const test={frame:0,stop:null,phase:-1}
   trial=test
   $('#obsTryWalk').textContent='停止试走'
   const tick=()=>{
      if(test!==trial)return
      const elapsed=performance.now()-start,phase=elapsed<duration?0:1
      if(elapsed>=duration*2)return endTrial()
      const plan={from:phase?target:home,to:phase?home:target,duration_ms:duration,elapsed_ms:elapsed-duration*phase}
      if(route)plan.points=phase?reverse:route.points
      const pose=window.petWalkAt(draft,plan)
      if(test.phase!==phase){
         test.phase=phase
         test.stop?.()
         test.stop=petController.tryWalk(art,asset.id,pose)
      }
      outputRect(pet,{...pose,size})
      test.frame=requestAnimationFrame(tick)
   }
   tick()
 }
 const active=()=>panel.open&&box.isConnected
 const fit=()=>{
   if(!draft||!active())return
   const factor=Math.min((well.clientWidth-24)/draft.width,(well.clientHeight-24)/draft.height)
   box.style.width=Math.max(1,draft.width*factor)+'px'
   box.style.height=Math.max(1,draft.height*factor)+'px'
   captions.fit()
 }
 const observer=new ResizeObserver(fit)
 observer.observe(well)
 const close=()=>{
    endTrial()
    observer.disconnect()
    canvasEditor=null
    apply.disabled=false
    panel.removeEventListener('cancel',guard)
    window.removeEventListener('pagehide',saveCanvas)
    saveCanvas()
 }
 window.addEventListener('pagehide',saveCanvas)
 const guard=e=>{if(submitting)e.preventDefault()}
 panel.addEventListener('cancel',guard)
 panel.addEventListener('close',close,{once:true})
 function draw(){
   endTrial()
   const r=draft,b=r.walk_area||full(),limit=Math.min(b.width,b.height)
   r.size=clamp(r.size,48,limit)
   r.x=clamp(r.x,b.x,b.x+b.width-r.size)
   r.y=clamp(r.y,b.y,b.y+b.height-r.size)
   showArea()
   captions.update(r,captionEditing)
   if(localIssue&&error.textContent===localIssue)error.textContent=''
   localIssue=nameIssue()||captions.problem()
   if(localIssue)error.textContent=localIssue
   width.value=r.width;height.value=r.height;color.value=r.color;fps.value=String(r.fps)
   size.max=scale.max=limit
   size.value=scale.value=r.size
   x.min=b.x;y.min=b.y;x.max=b.x+b.width-r.size;y.max=b.y+b.height-r.size
   x.value=r.x;y.value=r.y
   const mode=r.width+'x'+r.height
   preset.value=Array.from(preset.options).some(o=>o.value===mode)?mode:''
   box.style.setProperty('--key',r.color==='green'?'#00ff00':'#0000ff')
   outputRect(pet,r)
   readout.textContent=r.width+' × '+r.height+' · '+r.fps+' fps · X '+r.x+'   Y '+r.y+'  ·  '+r.size+' px'
   fit()
   queueCanvas()
 }
 function resize(w,h){
   if(!draft)return
   if(!Number.isInteger(w)||!Number.isInteger(h)||Math.min(w,h)<240||Math.max(w,h)>1920||w%2||h%2||w*h>2073600){
     error.textContent='宽高须为 240 到 1920 之间的偶数，总像素不超过 1920 × 1080。'
     return
   }
   error.textContent=''
   const d=draft
   const next=clamp(d.size*Math.min(w,h)/Math.min(d.width,d.height),48,Math.min(w,h))
   const position=(p,total,target)=>total===d.size?(target-next)/2:p*(target-next)/(total-d.size)
   draft={...d,width:w,height:h,size:next,x:clamp(position(d.x,d.width,w),0,w-next),y:clamp(position(d.y,d.height,h),0,h-next)}
   captions.resize(d,draft)
   lastArea=null
   if(d.walk_area){
      const a=d.walk_area
      draft.walk_area=moveArea({x:a.x*w/d.width,y:a.y*h/d.height,width:a.width*w/d.width,height:a.height*h/d.height})
   }
   draw()
 }
 preset.onchange=()=>{
   if(!preset.value){width.focus();width.select();return}
   resize(...preset.value.split('x').map(Number))
 }
 width.onchange=height.onchange=()=>resize(width.valueAsNumber,height.valueAsNumber)
 color.onchange=()=>{draft.color=color.value;draw()}
 fps.onchange=()=>{draft.fps=Number(fps.value);draw()}
 $('#obsKeyPreview').onchange=e=>{
   box.toggleAttribute('data-key',e.target.checked)
   remember({key_preview:e.target.checked})
 }
 function changeSize(n){
   const old=draft.size
   draft.size=clamp(n,48,Number(size.max))
   draft.x+=(old-draft.size)/2;draft.y+=old-draft.size
   draw()
 }
 size.onchange=()=>{if(size.value)changeSize(size.valueAsNumber)}
 scale.oninput=()=>changeSize(scale.valueAsNumber)
 x.onchange=()=>{if(x.value){draft.x=x.valueAsNumber;draw()}}
 y.onchange=()=>{if(y.value){draft.y=y.valueAsNumber;draw()}}
 $('#obsCenter').onclick=()=>{const b=draft.walk_area||full();draft.x=b.x+(b.width-draft.size)/2;draft.y=b.y+(b.height-draft.size)/2;draw()}
 $('#obsReset').onclick=()=>{lastArea=null;captions.resize(draft,defaults);draft=structuredClone(defaults);error.textContent='';draw()}
 pet.onkeydown=zone.onkeydown=e=>{
   if(!draft||submitting)return
   const move={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key]
   if(!move)return
   e.preventDefault()
   const rect=e.currentTarget===zone?draft.walk_area:draft
   if(!rect)return
   rect.x+=move[0]*(e.shiftKey?10:1);rect.y+=move[1]*(e.shiftKey?10:1)
   if(rect!==draft)moveArea(rect)
   draw()
 }
 pet.onpointerdown=zone.onpointerdown=e=>{
   if(!draft||submitting||captionEditing||e.button!==0||drag)return
   e.preventDefault()
   endTrial()
   const node=e.currentTarget,area=node===zone
   if(area!==editing || (area&&!draft.walk_area))return
   node.focus({preventScroll:true})
   node.setPointerCapture(e.pointerId)
   drag={id:e.pointerId,x:e.clientX,y:e.clientY,rect:{...(area?draft.walk_area:draft)},area,handle:e.target.dataset.handle}
 }
 pet.onpointermove=zone.onpointermove=e=>{
   if(!drag||e.pointerId!==drag.id)return
   const r=drag.rect,h=drag.handle,b=box.getBoundingClientRect()
   const dx=(e.clientX-drag.x)*draft.width/b.width,dy=(e.clientY-drag.y)*draft.height/b.height
   if(drag.area){
     if(!h)draft.walk_area=moveArea({...r,x:r.x+dx,y:r.y+dy})
     else{
       const west=h.endsWith('w'),north=h.startsWith('n')
       const x=west?clamp(r.x+dx,0,draft.x):r.x
       const y=north?clamp(r.y+dy,0,draft.y):r.y
       const right=west?r.x+r.width:clamp(r.x+r.width+dx,draft.x+draft.size,draft.width)
       const bottom=north?r.y+r.height:clamp(r.y+r.height+dy,draft.y+draft.size,draft.height)
       draft.walk_area={x,y,width:right-x,height:bottom-y}
     }
   }else if(!h){draft.x=r.x+dx;draft.y=r.y+dy}
   else{
     const west=h.endsWith('w'),north=h.startsWith('n')
     const bounds=draft.walk_area||full()
     const limit=Math.min(west?r.x+r.size-bounds.x:bounds.x+bounds.width-r.x,north?r.y+r.size-bounds.y:bounds.y+bounds.height-r.y)
     const delta=Math.abs(dx)>Math.abs(dy)?(west?-dx:dx):(north?-dy:dy)
     draft.size=clamp(r.size+delta,48,limit)
     draft.x=r.x+(west?r.size-draft.size:0);draft.y=r.y+(north?r.size-draft.size:0)
   }
   draw()
 }
 for(const node of [pet,zone])node.onlostpointercapture=node.onpointercancel=node.onpointerup=()=>{drag=null;queueCanvas()}
 apply.disabled=true
 apply.textContent='完成'
 canvasEditor=async()=>{
   if(!draft||submitting)return
   if(width.valueAsNumber!==draft.width||height.valueAsNumber!==draft.height){
     resize(width.valueAsNumber,height.valueAsNumber)
     if(error.textContent)return
   }
   endTrial()
   if(draft.walk_area&&draft.walk_area.width===draft.size&&draft.walk_area.height===draft.size){
      chooseMode('walk');error.textContent='请扩大行走范围或取消允许行走。';return
   }
   submitting=true
   power.disabled=apply.disabled=$('#close').disabled=$('#obsControls').disabled=true
   error.textContent=''
   try{
     if(await saveCanvas())panel.close()
   }catch(e){
     error.textContent=e.stale?'宠物或布局已更新，请重新打开 OBS 面板。':e.message
   }finally{
     submitting=false
     apply.disabled=$('#close').disabled=$('#obsControls').disabled=false
     power.disabled=assistant?.obs?.supported===false
   }
 }
 function loadView(data,next){
   const config=next==='portrait'?data.portrait:data
   if(!config)throw new Error('未收到竖屏配置，请刷新页面')
   view=next
   library=data
   revision=data.revision
   lastArea=null
   localIssue=error.textContent=note.textContent=''
   for(const button of views){
     button.disabled=false
     button.setAttribute('aria-pressed',String(button.dataset.view===view))
   }
   streamId.disabled=false
   streamId.value=config.stream_id||view
   draft=structuredClone(config.canvas)
   defaults=view==='portrait'?data.portrait_default:data.canvas_default
   captions.load(config.captions)
   savedCanvas=snapshotKey()
   power.checked=!!config.stream_enabled
   power.setAttribute('aria-label',(view==='portrait'?'竖屏':'横屏')+'视频流')
   power.disabled=assistant?.obs?.supported===false
   updateObsState()
   draw()
 }
 for(const button of views)button.onclick=async()=>{
   const next=button.dataset.view
   if(!draft||submitting||next===view||drag||captions.editing())return
   if(!streamId.reportValidity())return
   endTrial()
   submitting=true
   streamId.disabled=power.disabled=apply.disabled=$('#close').disabled=$('#obsControls').disabled=true
   try{
     if(await saveCanvas()&&active())loadView(library,next)
   }catch(e){error.textContent=e.message}
   finally{
     submitting=false
     streamId.disabled=apply.disabled=$('#close').disabled=$('#obsControls').disabled=false
     power.disabled=assistant?.obs?.supported===false
   }
 }
 streamId.oninput=()=>{
   if(!draft)return
   note.textContent=''
   draw()
   updateObsState()
 }
 streamId.onchange=()=>{if(draft&&!localIssue&&!submitting)saveCanvas()}
 function nameIssue(){
   if(!/^[a-z][a-z0-9_-]{0,31}$/.test(streamId.value))return streamId.title
   const other=view==='portrait'?library?.stream_id:library?.portrait?.stream_id
   return streamId.value===other?'横屏和竖屏的流名称不能相同':''
 }
 async function init(){
   if(!petController?.readCanvas)throw new Error('请刷新控制台后再打开画布。')
   const data=await petController.readCanvas()
   if(!active())return
   if(data.blocked)throw new Error('宠物配置不可读，请检查服务端存储。')
   $('#obsKeyPreview').checked=!!preferences?.key_preview
   box.toggleAttribute('data-key',!!preferences?.key_preview)
   asset={id:data.selected}
   fps.replaceChildren(...data.fps_options.map(v=>new Option(v+' fps',String(v))))
   loadView(data,view)
   let icon
   if(data.selected==='builtin'){
     icon=$('#petSample #pet').cloneNode(true)
     icon.removeAttribute('hidden');icon.removeAttribute('class')
   }else{
     icon=new Image()
     icon.alt='宠物'
     icon.style.objectFit='contain'
     icon.style.objectPosition=data.manifest.anchor.join('% ')+'%'
     icon.onerror=()=>{error.textContent='无法读取宠物预览，请重新打开面板。'}
     icon.src='/api/models/pets/idle/'+encodeURIComponent(revision)
   }
   icon.style.width=icon.style.height='100%'
   art.replaceChildren(icon)
   $('#obsControls').disabled=apply.disabled=false
 }
 init().catch(e=>{if(active()){error.textContent=e.message;readout.textContent='无法读取布局'}})
}
let current
for(const button of root.querySelectorAll('[data-open]')){
 button.onclick=()=>{
  if(button.dataset.open==='model')return window.openModelPanel(root)
  current=config[button.dataset.open]
  $('#heading').textContent=current[0]
  $('#fields').innerHTML=current[1]
  const editing=current===config.role
  panel.toggleAttribute('data-role-editor',editing)
  panel.toggleAttribute('data-obs',current===config.obs)
  $('#visionInObs').hidden=current!==config.obs
  $('#roleDefault').hidden=!editing
  if(editing)fillRole(current[3])
  $('#apply').textContent='完成'
  panel.showModal()
  if(current===config.obs)setupObsPanel()
 }
}
function fillRole(values){
 $('#fields').querySelectorAll('input,textarea').forEach((el,i)=>{
  el.value=values[i]
  el.scrollTop=0
  el.setCustomValidity('')
  el.oninput=()=>{
   el.setCustomValidity(el.value.trim()?'':'请填写内容')
   saveRole(350)
  }
  el.onchange=()=>saveRole(0)
 })
}
function saveRole(delay){
 if(current!==config.role||!$('#settings').checkValidity())return
 const [name,prompt]=Array.from($('#fields').querySelectorAll('input,textarea'),el=>el.value.trim())
 config.role[3]=[name,prompt]
 $('#nameText').textContent=name
 return remember({role:{name,prompt}},delay)
}
$('#roleDefault').onclick=()=>{fillRole(defaultRole);saveRole(0)}
$('#close').onclick=()=>{flushPreferences();panel.close()}
$('#settings').onsubmit=async e=>{
 e.preventDefault()
 if(current===config.obs){canvasEditor?.();return}
 if(current===config.role&&!await saveRole(0))return
 panel.close()
}
loadPreferences()
})()
