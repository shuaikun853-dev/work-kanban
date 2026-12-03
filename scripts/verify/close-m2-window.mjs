/**
 * 通过 CDP 真实点击标题栏关闭按钮，用于编排脚本在普通窗口关闭消息无效时
 * 做优雅退出兜底（不强制结束进程）。
 *
 * 用法：node scripts/verify/close-m2-window.mjs <port>
 * 退出码：0 = 已点击关闭按钮（进程退出由编排脚本 WaitForExit 断言）；
 *         2 = CDP 不可用/找不到窗口按钮（无法优雅关闭）。
 *
 * 本脚本只做一次真实 UI 点击，不读写数据库、不写证据文件，不绕过任何 UAT 守卫。
 */

const port = Number(process.argv[2] ?? '9360');
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function findPageTarget() {
  for (let attempt = 0; attempt < 120; attempt += 1) {
    try {
      const response = await fetch(`http://127.0.0.1:${port}/json/list`);
      if (response.ok) {
        const targets = await response.json();
        const page = targets.find(
          (target) => target.type === 'page' && typeof target.webSocketDebuggerUrl === 'string'
        );
        if (page) {
          return page;
        }
      }
    } catch {
      // CDP 尚未就绪；继续短暂等待。
    }
    await sleep(250);
  }
  return null;
}

const target = await findPageTarget();
if (target === null) {
  console.error(`CDP page target not found on port ${port}`);
  process.exit(2);
}

const socket = new WebSocket(target.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  socket.addEventListener('open', resolve, { once: true });
  socket.addEventListener('error', reject, { once: true });
});

const result = await new Promise((resolve, reject) => {
  const timer = setTimeout(() => reject(new Error('CDP evaluate timeout')), 10000);
  socket.addEventListener('message', (event) => {
    let message;
    try {
      message = JSON.parse(event.data);
    } catch {
      return;
    }
    if (message.id !== 1) {
      return;
    }
    clearTimeout(timer);
    resolve(message.result);
  });
  socket.send(
    JSON.stringify({
      id: 1,
      method: 'Runtime.evaluate',
      params: {
        expression: `(() => {
          const button = document.querySelector('.window-control--close');
          if (!button || button.disabled) return false;
          button.click();
          return true;
        })()`,
        returnByValue: true,
        userGesture: true
      }
    })
  );
});

socket.close();
const clicked = result?.result?.value === true;
console.log(clicked ? 'CLOSE_BUTTON_CLICKED=true' : 'CLOSE_BUTTON_CLICKED=false');
if (!clicked) {
  process.exit(2);
}
process.exit(0);
