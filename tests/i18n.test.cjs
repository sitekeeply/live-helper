const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const {runInNewContext, Script} = require('node:vm');

const read = file => readFileSync(join(__dirname, '..', 'static', file), 'utf8');
const html = read('index.html');

function load(navigator) {
  const document = {documentElement: {}};
  const ui = runInNewContext(read('i18n.js') + '\n({t, locale, english, installationMessage})', {navigator, document});
  assert.equal(document.documentElement.lang, ui.locale);
  return ui;
}

test('language preferences use the first supported entry and default to English', () => {
  assert.equal(load({languages: ['zh-Hant-TW', 'en']}).locale, 'zh-CN');
  assert.equal(load({languages: ['en-GB', 'zh-CN']}).locale, 'en');
  assert.equal(load({languages: ['fr', 'zh-HK']}).locale, 'zh-CN');
  assert.equal(load({language: 'zh_CN'}).locale, 'zh-CN');
  assert.equal(load({language: 'de-DE'}).locale, 'en');
  assert.equal(load({}).locale, 'en');
});

test('all labels, accessible names and prompts in the initial page have English text', () => {
  const {t} = load({language: 'en-US'});
  const markup = html.split('<body>')[1].split('<script>')[0];
  const labels = [...markup.matchAll(/>([^<>]+)<|(?:aria-label|placeholder|title)="([^"]+)"/g)];
  for (const [, body, attr] of labels) {
    const source = (body || attr).trim().replaceAll('&amp;', '&');
    if (/\p{Script=Han}/u.test(source)) assert.doesNotMatch(t(source), /\p{Script=Han}/u, source);
  }
  assert.equal(t('音色工作台'), 'Voice Workbench');
  assert.equal(t('复制 API'), 'Copy API');
  assert.equal(t('认真'), 'Serious');
});

test('dynamic strings retain their parameters and leave application data intact', () => {
  const en = load({languages: ['en']});
  const zh = load({languages: ['zh']});
  const slots = s => (s.match(/\{\d+\}/g) || []).sort();
  for (const [source, translated] of Object.entries(en.english)) {
    assert.deepEqual(slots(translated), slots(source), source);
    assert.equal(zh.t(source), source);
    assert.doesNotMatch(translated, /\p{Script=Han}/u);
  }
  const script = html.split('<script>')[1].split('</script>')[0];
  new Script(script);
  for (const [, key] of script.matchAll(/\bt\('([^']+)'/g)) {
    assert.ok(Object.hasOwn(en.english, key), key);
  }
  assert.equal(en.t('编辑 {0}', '早报 {1}'), 'Edit 早报 {1}');
  assert.equal(en.t('删除 {0} {1} 的生成记录', '11:30', 'Voice'), 'Delete recording for Voice at 11:30');
  assert.equal(en.installationMessage('正在下载 model.pt · 62%'), 'Downloading model.pt · 62%');
  assert.equal(en.installationMessage('正在安装 GPT-SoVITS 的 Python 依赖'), 'Installing Python dependencies for GPT-SoVITS');
  assert.equal(zh.installationMessage('正在安装 GPT-SoVITS · model.bin'), '正在安装 GPT-SoVITS · model.bin');
});
