// Offline browser API contract. No page, network or live events are used.
const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const code = readFileSync(join(__dirname, '..', 'src', 'collection', 'observe.js'), 'utf8');
const origin = 'https://room.test';
const session = '1';
const poll = {
  name: origin + '/webcast/im/fetch/?ignored=query',
  responseStatus: 200, initiatorType: 'xmlhttprequest',
  responseStart: 1, transferSize: 300, encodedBodySize: 0, decodedBodySize: 0,
};

function install(PerformanceObserver) {
  const panel = {isConnected: true, querySelectorAll: () => [], querySelector: () => null};
  const liveRoom = {
    probe: () => ({state: 'live', session}),
    controls: () => ({root: panel, feed: panel}),
    onTarget: () => true, blockReason: () => null, visible: () => true,
    notice: () => null, metadata: () => ({id: session, status: 2}),
  };
  const scope = {
    liveRoom, PerformanceObserver, TextEncoder, URL, location: {origin}, navigator: {onLine: true},
    MutationObserver: class { observe() {} disconnect() {} },
  };
  assert.equal(runInNewContext(code, scope).state, 'live');
  return scope;
}

test('only measurable same-origin interaction polls change response counts', () => {
  let notify, disconnected = false;
  const page = install(class {
    constructor(callback) { notify = data => callback({getEntries: () => data}); }
    observe(options) { assert.equal(options.entryTypes.join(','), 'resource'); }
    disconnect() { disconnected = true; }
  });
  notify([
    {name: 'https://other.test/webcast/im/fetch/'}, {name: origin + '/webcast/room/'},
    {name: origin + '/webcast/im/fetch/extra'}, {name: 'invalid'},
    {responseStatus: 0}, {responseStatus: 403}, {responseStart: 0}, {transferSize: 0},
    {initiatorType: 'script'}, {encodedBodySize: 42}, {decodedBodySize: undefined},
  ].map(change => ({...poll, ...change})));
  assert.equal(page.takeLiveEvents().stats.empty_polls, 0);
  notify([poll, {...poll, initiatorType: 'fetch', name: origin + '/webcast/im/fetch'}]);
  notify([{...poll, encodedBodySize: 20, decodedBodySize: 40}]);
  const result = page.takeLiveEvents();
  assert.equal(result.stats.empty_polls, 2);
  assert.equal(result.stats.polls_with_body, 1);
  assert.equal(result.events.length, 0);
  assert.doesNotMatch(JSON.stringify(result), /room\.test|ignored|query/);
  page.navigator.onLine = false;
  assert.equal(page.takeLiveEvents().state, 'disconnected');
  assert.equal(disconnected, true);
});

test('a late sign-in gate stops quiet feeds without waiting for a DOM mutation', () => {
  let disconnected = false;
  const page = install(class {
    observe() {}
    disconnect() { disconnected = true; }
  });
  assert.equal(page.takeLiveEvents().state, 'live');
  page.liveRoom.blockReason = () => 'login_required';
  const stopped = page.takeLiveEvents();
  assert.equal(stopped.state, 'login_required');
  assert.equal(stopped.events, undefined);
  assert.equal(disconnected, true);
  page.liveRoom.blockReason = () => null;
  assert.equal(page.takeLiveEvents().state, 'login_required');
});

test('browsers without timing support still observe the page', () => {
  const result = install(undefined).takeLiveEvents();
  assert.equal(result.state, 'live');
  assert.equal(result.stats.empty_polls + result.stats.polls_with_body, 0);
});

test('the local tab check displays the code it runs and matches the collector selectors', () => {
  const html = readFileSync(join(__dirname, '..', 'examples', 'chat-dom-check.html'), 'utf8');
  const room = readFileSync(join(__dirname, '..', 'src', 'collection', 'room.js'), 'utf8');
  const link = {addEventListener() {}};
  const source = {};
  const document = {getElementById: id => ({check: link, source})[id]};
  runInNewContext(html.split('<script>')[1].split('</script>')[0], {document});
  assert.ok(link.href.startsWith('javascript:'));
  const bookmark = decodeURIComponent(link.href.slice('javascript:'.length));
  assert.equal(bookmark, source.textContent);
  for (const [file, keys] of [[room, ['panel', 'list']], [code, ['item', 'nickname', 'wrapper', 'body', 'emoji', 'giftRow', 'traySelector']]]) {
    for (const key of keys) {
      const selector = file.split("const " + key + " = '")[1].split("'")[0];
      assert.ok(bookmark.includes(selector), key);
    }
  }
  // Off-target pages must not be inspected, even when launched from a bookmark.
  for (const location of [
    {origin: 'https://example.org', pathname: '/1'},
    {origin: 'https://live.douyin.com', pathname: '/'},
  ]) {
    let notice = false;
    runInNewContext(bookmark, {location, alert: () => { notice = true; }});
    assert.equal(notice, true);
  }
});
