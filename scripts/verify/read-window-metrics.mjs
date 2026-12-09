/**
 * 只读读取指定 CDP 端口的 WebView 视口指标；供窗口尺寸专项编排轮询使用。
 *
 * 用法：node scripts/verify/read-window-metrics.mjs <port>
 * 输出一行 JSON：{innerWidth,innerHeight,outerWidth,outerHeight,devicePixelRatio,screenWidth,screenHeight}
 */
const port = Number(process.argv[2] ?? '');
if (!Number.isInteger(port) || port <= 0 || port > 65535) {
  console.error('INVALID_PORT');
  process.exit(2);
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function findPageTarget() {
  for (let attempt = 0; attempt < 40; attempt += 1) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`);
      if (response.ok) {
        const targets = await response.json();
        const page = targets.find(
          (target) => target.type === 'page' && typeof target.webSocketDebuggerUrl === 'string'
        );
        if (page) return page;
      }
    } catch {
      // retry
    }
    await sleep(250);
  }
  console.error('CDP_UNAVAILABLE');
  process.exit(2);
}

const target = await findPageTarget();
const socket = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  socket.addEventListener('open', resolve, { once: true });
  socket.addEventListener('error', reject, { once: true });
});

const result = await new Promise((resolve, reject) => {
  const timer = setTimeout(() => reject(new Error('CDP_TIMEOUT')), 10_000);
  socket.addEventListener('message', (event) => {
    const message = JSON.parse(event.data);
    if (message.id !== 1) return;
    clearTimeout(timer);
    if (message.error) reject(new Error(JSON.stringify(message.error)));
    else resolve(message.result);
  });
  socket.send(
    JSON.stringify({
      id: 1,
      method: 'Runtime.evaluate',
      params: {
        expression: `({
          innerWidth: window.innerWidth,
          innerHeight: window.innerHeight,
          outerWidth: window.outerWidth,
          outerHeight: window.outerHeight,
          devicePixelRatio: window.devicePixelRatio,
          screenWidth: window.screen.width,
          screenHeight: window.screen.height
        })`,
        returnByValue: true
      }
    })
  );
}).catch((error) => {
  console.error(String(error));
  process.exit(2);
});

socket.close();
console.log(JSON.stringify(result.result.value));
process.exit(0);
