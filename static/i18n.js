// UI strings only. Keep the server's original emotion codes and stored voice data.
function preferredLanguage({ languages, language }) {
  const first = [...(languages || []), language].find(tag => /^(zh|en)(?:[-_]|$)/i.test(tag));
  return /^zh/i.test(first) ? 'zh-CN' : 'en';
}

const locale = preferredLanguage(navigator);
document.documentElement.lang = locale;

const english = {
  'Live Helper · 直播控制台': 'Live Helper · Live console',
  '控制台': 'Console',
  '直播助理': 'Live assistant',
  '音色控制台': 'Voice console',
  '音色工作台': 'Voice Workbench',
  '连接中': 'Connecting',
  '正在生成': 'Generating',
  '引擎设置': 'Engine settings',
  '启动时预加载': 'Preload at startup',
  '预加载后模型常驻显存，切换音色更快。关闭开关不会卸载已加载的模型。':
    'Keep models in memory for faster voice switching. Turning this off leaves loaded models in memory until restart.',
  '预加载 CosyVoice': 'Preload CosyVoice',
  '预加载 GPT-SoVITS': 'Preload GPT-SoVITS',
  '重试安装': 'Retry installation',
  '语音合成': 'Text to speech',
  '输入文字，': 'Enter text, ',
  '选择音色和情绪，': 'choose a voice and tone, ',
  '听听效果。': 'then listen.',
  '试听文字': 'Text to synthesize',
  '输入或粘贴要合成的文字…': 'Type or paste text here…',
  '音色': 'Voice',
  '正在加载音色…': 'Loading voices…',
  '情绪': 'Tone',
  '亲切': 'Warm',
  '开心': 'Happy',
  '安慰': 'Gentle',
  '认真': 'Serious',
  '兴奋': 'Excited',
  '生成试听': 'Generate speech',
  '音色与历史': 'Voices and history',
  '我的音色': 'My voices',
  '新建音色': 'New voice',
  '生成历史': 'History',
  '清空全部': 'Clear all',
  '暂无生成记录': 'No recordings yet',
  '取消': 'Cancel',
  '关闭': 'Close',

  // Voice editor
  '编辑音色': 'Edit voice',
  '音色名称': 'Voice name',
  '比如：助播 · 亲切版': 'e.g. Warm narrator',
  '引擎': 'Engine',
  'CosyVoice（通畅、带情绪）': 'CosyVoice (expressive)',
  'GPT-SoVITS（最像本人）': 'GPT-SoVITS (voice cloning)',
  '语速': 'Speed',
  '情绪指令': 'Style instructions',
  '请用亲切有活力的语气说，语速适中。': 'Speak warmly and energetically at a moderate pace.',
  '温度': 'Temperature',
  '累计概率': 'Top P',
  '重复惩罚': 'Repetition penalty',
  '参考音频对应的文字': 'Reference transcript',
  'GPT 需要': 'Required for GPT-SoVITS',
  '参考音频里说的那句话': 'Enter the exact words in the clip',
  'GPT 权重文件名': 'GPT weights filename',
  'voice.ckpt（留空用默认）': 'voice.ckpt (blank for default)',
  'SoVITS 权重文件名': 'SoVITS weights filename',
  'voice.pth（留空用默认）': 'voice.pth (blank for default)',
  '参考音频': 'Reference audio',
  '可选': 'Optional',
  '录制参考音频': 'Record audio',
  '上传音频文件': 'Upload audio',
  '备注': 'Notes',
  '这个音色适合什么场景': 'When to use this voice',
  '保存音色': 'Save voice',
  '选择此音色': 'Select this voice',
  '编辑': 'Edit',
  '删除': 'Delete',
  '编辑 {0}': 'Edit {0}',
  '删除 {0}': 'Delete {0}',
  '还没有音色': 'No voices yet',
  'CosyVoice 默认音色': 'CosyVoice default',
  'GPT 默认音色': 'GPT default',
  'CosyVoice 自带音色': 'CosyVoice sample',
  'CosyVoice 默认参考': 'CosyVoice default clip',
  'CosyVoice 自带参考': 'CosyVoice sample clip',
  'GPT 默认参考': 'GPT default clip',
  '（未配置）': ' (not configured)',
  '给音色起个名字': 'Enter a voice name.',
  '删除这个音色并撤销它的全部 API 链接？': 'Delete this voice and revoke all its API links?',
  '无需参考音频': 'No reference needed',
  '请选择参考音频': 'Choose a clip',
  '参考音频试听': 'Reference audio preview',
  '原参考音频不可用，请重新选择': 'Clip unavailable. Choose another clip.',
  '暂无参考音频，请录制或上传': 'Record or upload a clip first',
  '建议录制约 10 秒自然说话的声音。也可以上传音频文件，最大 24 MiB，保留前 120 秒。':
    'Record about 10 seconds of natural speech or upload a clip up to 24 MiB. Only the first 120 seconds are kept.',
  '当前无法直接录音。请用 localhost 或 HTTPS 打开，或上传录好的音频文件。':
    'Recording is unavailable. Open the console on localhost or over HTTPS, or upload an audio file.',
  '正在保存参考音频…': 'Saving reference audio…',
  '参考音频已保存：{0}，点保存音色即可。': 'Saved the clip “{0}”. Select Save voice to use it.',
  '停止录音': 'Stop recording',
  '正在打开麦克风，请在浏览器中允许录音。': 'Opening the microphone. Allow recording in your browser.',
  '录音-': 'Recording-',
  '正在录音，读一两句自然的话，10 秒左右最好。': 'Recording… Speak naturally for about 10 seconds.',
  '麦克风打不开（{0}）。请检查麦克风权限，或上传录好的音频文件。':
    'Microphone unavailable ({0}). Check permissions or upload an audio file.',

  // Exported TTS links
  '复制 API': 'Copy API',
  '一键生成并复制永久 API 地址': 'Create and copy a permanent API URL',
  '生成并复制 {0} 的永久 TTS API 地址': 'Create and copy a permanent TTS URL for {0}',
  '设置有效期或撤销链接': 'Set an expiry or revoke links',
  '管理 {0} 的 API 链接和有效期': 'Manage API links and expiry for {0}',
  '导出 TTS API': 'Export TTS API',
  '链接固定当前保存的音色参数，之后编辑音色不会影响它。请妥善保存含密钥的地址，关闭后无法再次查看。':
    'The link keeps the current voice settings, even after edits. Save the URL securely. Its key is only visible until you close this dialog.',
  '新链接有效期': 'Link lifetime',
  '永久有效': 'Never expires',
  '1 小时': '1 hour',
  '1 天': '1 day',
  '7 天': '7 days',
  '30 天': '30 days',
  '指定时间': 'Custom',
  '生成并复制': 'Create and copy',
  '到期时间（本地时间）': 'Expiry (local time)',
  'API 地址 ·': 'API URL ·',
  '复制': 'Copy',
  'POST 发送 JSON': 'POST JSON',
  '{"text":"你好"}': '{"text":"Hello"}',
  '，或在地址后加': ' or append',
  '&text=你好': '&text=Hello',
  '发起 GET 请求。返回 WAV 音频，不写入生成历史。': 'for GET. Both return a WAV file without adding it to history.',
  '已导出的链接': 'Exported links',
  '已过期': 'Expired',
  '{0} 到期': 'Expires {0}',
  '{0} 创建': 'Created {0}',
  '撤销链接 {0}': 'Revoke link {0}',
  '撤销': 'Revoke',
  '已复制含密钥的地址': 'URL and key copied.',
  '地址已生成，请手动复制': 'URL created. Copy it manually.',
  '请选择未来的到期时间': 'Select a time in the future.',
  '撤销 {0}？使用这个地址的应用将无法继续调用。': 'Revoke {0}? Apps using this URL will lose access.',

  // Playback and history
  '删除这条记录': 'Delete this recording',
  '删除 {0} {1} 的生成记录': 'Delete recording for {1} at {0}',
  '生成 {0}s': 'Took {0}s',
  '删除这条生成记录？': 'Delete this recording?',
  '清空全部 {0} 条生成记录？': 'Clear all history ({0})?',
  '包含列表中未显示的 {0} 条记录。': 'This includes {0} hidden from the list. ',
  '对应的 WAV 文件将同时删除，此操作无法撤销。': 'The corresponding WAV files will also be deleted. This cannot be undone.',
  '确认删除': 'Delete',
  '确认清空': 'Clear all',
  '无法刷新生成历史，请重新加载页面。': 'Could not refresh history. Reload the page.',
  '先输入文字': 'Enter some text first.',
  '请输入 1 至 1000 字': 'Enter between 1 and 1,000 characters.',
  '请先新建音色': 'Create a voice first.',
  '正在生成…': 'Generating…',
  '正在生成，首次加载模型可能需要一些时间…': 'Generating speech… Loading the model for the first time may take a while.',
  '生成结果': 'Generated speech',
  '生成用了 {0} 秒': 'Generated in {0}s',
  '下载音频': 'Download audio',

  // Engine and installer messages from the local service
  '未加载': 'Unloaded',
  '连接断开': 'Offline',
  '就绪': 'Ready',
  '已停止': 'Stopped',
  '已停止，生成时重试': 'Stopped. The next request will retry.',
  '加载中': 'Loading',
  '待预热': 'Warm-up pending',
  '已加载，待预热': 'Loaded. Waiting to warm up.',
  '缺少参考': 'Clip needed',
  '已加载，待配置参考音频预热': 'Loaded. Add reference audio to warm up.',
  '预热中': 'Warming up',
  '加载失败': 'Load failed',
  '加载失败，请检查本机引擎配置': 'Load failed. Check the local engine settings.',
  '推理失败': 'Inference failed',
  '推理失败，请检查音色或引擎': 'Inference failed. Check the voice or engine.',
  '推理失败，未生成有效音频': 'Inference failed. No valid audio was produced.',
  '预热失败': 'Warm-up failed',
  '预热失败，未生成有效音频': 'Warm-up failed. No valid audio was produced.',
  '生成失败': 'Generation failed',
  '生成失败：无有效音频': 'Generation failed. No valid audio was produced.',
  '引擎中断': 'Interrupted',
  '（按需加载）': ' (on demand)',
  '正在准备语音引擎，首次安装需要联网下载模型': 'Preparing speech engines. The first installation needs internet access to download models.',
  '正在重新准备语音引擎': 'Retrying speech engine installation…',
  '语音引擎安装失败。请检查网络、磁盘空间和 runtime/install.log 后重试。':
    'Engine installation failed. Check your connection, free disk space and runtime/install.log, then retry.',
  '正在安装 Fun-CosyVoice3 和 GPT-SoVITS v2ProPlus': 'Installing Fun-CosyVoice3 and GPT-SoVITS v2ProPlus',
  '正在安装中文读音和语言识别资源': 'Installing Chinese pronunciation and language detection resources',
  '模型安装完成，正在准备语音引擎': 'Models installed. Preparing speech engines…',
  '正在下载 {0}': 'Downloading {0}',
  '正在安装 {0}': 'Installing {0}',
  '正在安装 {0} 的 Python 依赖': 'Installing Python dependencies for {0}',

  // Validation and service errors
  '无法连接工作台，请检查本地服务': 'Cannot reach the workbench. Check the local service.',
  '请求失败': 'Request failed',
  '请求失败（{0}）': 'Request failed ({0})',
  '音色或链接不存在': 'Voice or link not found.',
  '有效期应为 1 秒至 10 年，或选择永久有效': 'Choose a lifetime from 1 second to 10 years, or select Never expires.',
  '请先设置可用的参考音频和权重': 'Set up valid reference audio and weights first.',
  '此音色已有 100 条有效链接，请先撤销不用的链接': 'This voice already has 100 active links. Revoke an unused link first.',
  '请仅提供 apikey 和 text': 'Provide only apikey and text.',
  'API 密钥无效或已过期': 'The API key is invalid or expired.',
  'POST 请求请仅在 JSON 中提供 text': 'Send only text in the JSON body of a POST request.',
  '音色引擎未配置': 'This voice’s engine is not configured.',
  '音色名称、引擎或参数无效': 'Check the voice name, engine and parameters.',
  '本地存储操作失败': 'Local storage operation failed.',
  '文件不存在': 'File not found.',
  '当前没有失败的安装任务': 'There is no failed installation to retry.',
  '请选择已配置或已上传的参考音频': 'Choose a configured or uploaded reference clip.',
  '请选择可信权重目录中的文件名': 'Choose a filename from the trusted weights directory.',
  '音色数量已达上限': 'Voice limit reached.',
  '无效的音频文件名': 'Invalid audio filename.',
  '生成历史已变更，未清空。请核对后重试。': 'History changed and was not cleared. Review the list and try again.',
  '删除未完成，请检查存储权限及音频是否被用作参考。': 'Deletion incomplete. Check storage permissions and whether the audio is used as a reference.',
  '该记录已不存在': 'This recording no longer exists.',
  '情绪无效': 'Invalid tone.',
  '音色不存在': 'Voice not found.',
  '内置引擎尚未安装完成，请查看安装进度': 'The built-in engines are still installing. Check the progress above.',
  '正在生成上一条，请稍候': 'Another request is in progress. Please wait.',
  '请先配置参考音频和可信权重': 'Configure reference audio and trusted weights first.',
  '本机语音引擎未就绪或推理失败，请检查配置': 'The local engine is unavailable or synthesis failed. Check the configuration.',
  '语音引擎未生成有效音频': 'The speech engine did not produce valid audio.',
  '转码繁忙': 'Audio conversion is busy. Try again.',
  '缺少 x-name': 'Missing x-name header.',
  '音频太短': 'The audio clip is too short.',
  '音频转码超时': 'Audio conversion timed out.',
  '找不到本机 FFmpeg': 'FFmpeg was not found on this machine.',
  '音频转码失败': 'Audio conversion failed.',
  '请使用主机 IP 或已配置的主机名访问': 'Use the host IP address or configured hostname.',
  '不允许跨来源写入': 'Cross-origin changes are not allowed.'
};

function t(message, ...values) {
  const text = locale === 'en' && Object.hasOwn(english, message) ? english[message] : message;
  return values.length ? text.replace(/\{(\d+)\}/g, (_, index) => values[index]) : text;
}

function installationMessage(message) {
  if (Object.hasOwn(english, message)) return t(message);
  const dependencies = message.match(/^正在安装 (.+) 的 Python 依赖$/);
  if (dependencies) return t('正在安装 {0} 的 Python 依赖', dependencies[1]);
  return message.replace(/^(正在安装|正在下载) (.+)$/, (_, verb, file) => t(verb + ' {0}', file));
}

// Run once before loading any user text, transcripts, filenames or custom engine names.
function localizePage() {
  if (locale === 'en') {
    document.title = t(document.title);
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const key = node.data.trim();
      if (Object.hasOwn(english, key)) node.data = node.data.replace(key, t(key));
    }
    for (const attr of ['aria-label', 'placeholder', 'title']) {
      for (const el of document.querySelectorAll('[' + attr + ']')) {
        el.setAttribute(attr, t(el.getAttribute(attr)));
      }
    }
  }
  document.documentElement.classList.add('localized');
}
