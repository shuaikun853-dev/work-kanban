/**
 * M1-01 待安排列表的查看 / 编辑操作检查。
 *
 * 前提：Debug 进程已用
 * `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=<port>`
 * 和 `WORKMANAGER_TEST_PORTABLE_ROOT=<D 盘隔离目录>` 启动。
 *
 * 用法：
 *   node scripts/verify/inspect-m1-01-ui.mjs <port> <outputDir>
 *   node scripts/verify/inspect-m1-01-ui.mjs <port> <outputDir> --restart
 *
 * 第一轮创建单条和多项目副本，打开编辑，保存，校验失败时保留输入。
 * `--restart` 在同一数据库上重新打开应用后，只读回已保存的值。
 */

import fs from 'node:fs';
import path from 'node:path';
import { randomUUID } from 'node:crypto';

const port = Number(process.argv[2] ?? '9341');
const outputDir = process.argv[3] ?? `D:\\WorkManager-test-data\\m1-01-ui-${Date.now()}`;
const restartMode = process.argv.includes('--restart');
fs.mkdirSync(outputDir, { recursive: true });

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const expectedPath = path.join(outputDir, 'expected.json');

async function findPageTarget() {
  let lastError = null;
  for (let attempt = 0; attempt < 1200; attempt += 1) {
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
        lastError = `no page target yet: ${JSON.stringify(targets)}`;
      } else {
        lastError = `HTTP ${response.status}`;
      }
    } catch (error) {
      lastError = String(error);
    }
    await sleep(250);
  }
  throw new Error(`CDP page target not found on port ${port}. Last error: ${lastError}`);
}

const pageTarget = await findPageTarget();
const socket = new WebSocket(pageTarget.webSocketDebuggerUrl);
await new Promise((resolve, reject) => {
  socket.addEventListener('open', resolve, { once: true });
  socket.addEventListener('error', reject, { once: true });
});

let nextId = 1;
const pending = new Map();
socket.addEventListener('message', (event) => {
  let message;
  try {
    message = JSON.parse(event.data);
  } catch {
    return;
  }
  const waiter = pending.get(message.id);
  if (!waiter) {
    return;
  }
  pending.delete(message.id);
  if (message.error) {
    waiter.reject(new Error(JSON.stringify(message.error)));
    return;
  }
  waiter.resolve(message.result);
});

function send(method, params = {}, timeoutMs = 20000) {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      pending.delete(id);
      reject(new Error(`CDP timeout waiting for ${method}`));
    }, timeoutMs);
    pending.set(id, {
      resolve: (value) => {
        clearTimeout(timer);
        resolve(value);
      },
      reject: (error) => {
        clearTimeout(timer);
        reject(error);
      }
    });
    socket.send(JSON.stringify({ id, method, params }));
  });
}

async function evaluate(expression) {
  const result = await send('Runtime.evaluate', {
    expression,
    returnByValue: true,
    awaitPromise: true,
    userGesture: true
  });
  if (result.exceptionDetails) {
    throw new Error(`Runtime.evaluate failed: ${JSON.stringify(result.exceptionDetails)}`);
  }
  return result.result.value;
}

const checks = [];
function check(name, pass, detail = '') {
  const text = typeof detail === 'string' ? detail : JSON.stringify(detail);
  checks.push({ name, pass: Boolean(pass), detail: text });
  console.log(`${pass ? 'PASS' : 'FAIL'} ${name}${text ? ` — ${text}` : ''}`);
  return Boolean(pass);
}

async function waitFor(expression, timeoutMs = 15000, label = expression) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      if (await evaluate(expression)) {
        return true;
      }
    } catch {
      // 页面刷新时执行上下文会短暂失效。
    }
    await sleep(150);
  }
  throw new Error(`Timed out waiting for: ${label}`);
}

async function screenshot(name) {
  const shot = await send('Page.captureScreenshot', { format: 'png', fromSurface: true });
  const filePath = path.join(outputDir, name);
  fs.writeFileSync(filePath, Buffer.from(shot.data, 'base64'));
  return filePath;
}

function clickByText(containerSelector, label) {
  return evaluate(`(() => {
    const scope = document.querySelector(${JSON.stringify(containerSelector)}) || document;
    const wanted = ${JSON.stringify(label)};
    const button = Array.from(scope.querySelectorAll('button')).find((item) => {
      const text = (item.textContent || '').replace(/\\s+/g, ' ').trim();
      return text === wanted || text.includes(wanted);
    });
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
}

async function directIpc(command, args) {
  const call =
    args === undefined
      ? `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)})`
      : `window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`;
  return evaluate(`(async () => {
    try {
      const value = await ${call};
      return { ok: true, value };
    } catch (error) {
      const payload = typeof error === 'string'
        ? error
        : (error && typeof error === 'object' ? JSON.stringify(error) : String(error));
      return { ok: false, error: payload };
    }
  })()`);
}

async function openPending() {
  await waitFor(
    `document.querySelector('.app-shell') !== null && document.querySelector('nav.sidebar') !== null`,
    20000,
    'app shell'
  );
  check('nav.today', (await clickByText('nav.sidebar', '今日工作')) === true);
  await waitFor(`(document.querySelector('h1') || {}).textContent === '今日工作'`, 8000, 'today page');
  check('view.pending', (await clickByText('.view-switcher', '待安排')) === true);
  await waitFor(
    `document.querySelector('[data-pending-list]') !== null || document.querySelector('.empty-state, [role="status"]') !== null`,
    15000,
    'pending settled'
  );
}

async function readDialog() {
  return evaluate(`(() => {
    const dialog = document.querySelector('[data-edit-work-item-dialog]');
    if (!dialog) return null;
    const value = (name) => {
      const element = dialog.querySelector('[data-edit-field="' + name + '"]');
      return element ? element.value : null;
    };
    const error = dialog.querySelector('[data-edit-error]');
    const hint = dialog.querySelector('#edit-work-item-title-hint');
    return {
      open: dialog.open === true,
      id: dialog.getAttribute('data-work-item-id'),
      title: value('title'),
      project: value('project'),
      importance: value('importance'),
      urgency: value('urgency'),
      dueDate: value('dueDate'),
      description: value('description'),
      workLink: value('workLink'),
      lifecycle: ((dialog.querySelector('[data-edit-lifecycle]') || {}).textContent || '').trim(),
      error: error ? error.innerText.replace(/\\s+/g, ' ').trim() : null,
      titleHint: hint ? hint.innerText.replace(/\\s+/g, ' ').trim() : null,
      saveDisabled: (() => {
        const button = Array.from(dialog.querySelectorAll('button')).find((item) =>
          (item.textContent || '').includes('保存')
        );
        return button ? button.disabled === true : null;
      })()
    };
  })()`);
}

async function openEdit(workItemId) {
  const opened = await evaluate(`(() => {
    const row = document.querySelector('[data-edit-work-item="' + ${JSON.stringify(workItemId)} + '"]');
    if (!row) return false;
    const button = Array.from(row.querySelectorAll('button')).find((item) =>
      (item.textContent || '').includes('查看')
    );
    if (!button || button.disabled) return false;
    button.click();
    return true;
  })()`);
  check(`edit.opened.${workItemId.slice(0, 8)}`, opened === true);
  await waitFor(
    `document.querySelector('[data-edit-work-item-dialog][open]') !== null && document.querySelector('[data-edit-field="title"]') !== null`,
    12000,
    'edit dialog fields'
  );
}

async function setField(name, value) {
  await evaluate(`(() => {
    const element = document.querySelector('[data-edit-field="' + ${JSON.stringify(name)} + '"]');
    if (!element) return false;
    element.focus();
    element.value = ${JSON.stringify(value)};
    element.dispatchEvent(new Event('input', { bubbles: true }));
    element.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  })()`);
}

function writeReport() {
  const report = {
    generatedAt: new Date().toISOString(),
    restartMode,
    port,
    outputDir,
    pass: checks.every((item) => item.pass),
    checks
  };
  const reportName = restartMode ? 'm1-01-ui-restart.json' : 'm1-01-ui.json';
  fs.writeFileSync(path.join(outputDir, reportName), JSON.stringify(report, null, 2), 'utf8');
  console.log(`M1-01 UI ${report.pass ? 'PASS' : 'FAIL'} checks=${checks.length}`);
  if (!report.pass) {
    process.exitCode = 1;
  }
}

try {
  await send('Runtime.enable');
  await send('Page.enable');
  await openPending();

  if (restartMode) {
    const expected = JSON.parse(fs.readFileSync(expectedPath, 'utf8'));
    await openEdit(expected.id);
    const dialog = await readDialog();
    check('restart.title', dialog.title === expected.title, dialog.title);
    check('restart.project', dialog.project === expected.projectId, dialog.project);
    check('restart.importance', dialog.importance === String(expected.importance), dialog.importance);
    check('restart.urgency', dialog.urgency === String(expected.urgency), dialog.urgency);
    check('restart.dueDate', dialog.dueDate === expected.dueDate, dialog.dueDate);
    check('restart.description', dialog.description === expected.description, dialog.description);
    check('restart.workLink', dialog.workLink === expected.workLink, dialog.workLink);
    check('restart.lifecycle', dialog.lifecycle === '待安排', dialog.lifecycle);
    const loaded = await directIpc('get_work_item', { id: expected.id });
    check('restart.get', loaded.ok === true && loaded.value.title === expected.title, loaded.ok ? loaded.value.title : loaded.error);
    const sibling = await directIpc('get_work_item', { id: expected.siblingId });
    check(
      'restart.siblingUntouched',
      sibling.ok === true && sibling.value.title === expected.siblingTitle,
      sibling.ok ? sibling.value.title : sibling.error
    );
    await screenshot('edit-after-restart.png');
    writeReport();
    socket.close();
    process.exit(process.exitCode ?? 0);
  }

  const projectA = await directIpc('create_project', { input: { name: '虚构项目甲' } });
  const projectB = await directIpc('create_project', { input: { name: '虚构项目乙' } });
  check('setup.projects', projectA.ok === true && projectB.ok === true, projectA.ok ? '' : projectA.error);
  if (!projectA.ok || !projectB.ok) {
    throw new Error('项目创建失败');
  }

  const single = await directIpc('create_work_item', {
    input: { title: '单条待编辑工作', projectId: projectA.value.id }
  });
  const copies = await directIpc('create_work_item_copies', {
    input: {
      requestId: randomUUID(),
      title: '多项目副本工作',
      projectIds: [projectA.value.id, projectB.value.id]
    }
  });
  check('setup.single', single.ok === true && single.value.projectId === projectA.value.id);
  check(
    'setup.copies',
    copies.ok === true && Array.isArray(copies.value.workItems) && copies.value.workItems.length === 2,
    copies.ok ? String(copies.value.workItems.length) : copies.error
  );
  if (!single.ok || !copies.ok) {
    throw new Error('工作创建失败');
  }
  const copyA = copies.value.workItems.find((item) => item.projectId === projectA.value.id);
  const copyB = copies.value.workItems.find((item) => item.projectId === projectB.value.id);

  await evaluate('location.reload()');
  await openPending();
  await waitFor(
    `document.querySelectorAll('[data-work-item-id]').length >= 3`,
    15000,
    'three pending rows'
  );
  await screenshot('pending-list.png');

  await openEdit(single.value.id);
  let dialog = await readDialog();
  check('a1.single.title', dialog.title === '单条待编辑工作', dialog.title);
  check('a1.single.project', dialog.project === projectA.value.id, dialog.project);
  check('a1.single.importance', dialog.importance === '', dialog.importance);
  check('a1.single.urgency', dialog.urgency === '', dialog.urgency);
  check('a1.single.dueDate', dialog.dueDate === '', dialog.dueDate);
  check('a1.single.description', dialog.description === '', dialog.description);
  check('a1.single.workLink', dialog.workLink === '', dialog.workLink);
  check('a1.single.lifecycle', dialog.lifecycle === '待安排', dialog.lifecycle);
  await screenshot('edit-single.png');
  check('a1.single.close', (await clickByText('[data-edit-work-item-dialog]', '关闭')) === true);
  await waitFor(
    `document.querySelector('[data-edit-work-item-dialog][open]') === null`,
    8000,
    'dialog closed'
  );

  await openEdit(copyB.id);
  dialog = await readDialog();
  check('a1.copy.title', dialog.title === '多项目副本工作', dialog.title);
  check('a1.copy.project', dialog.project === projectB.value.id, dialog.project);
  check('a1.copy.lifecycle', dialog.lifecycle === '待安排', dialog.lifecycle);
  check('a1.copy.close', (await clickByText('[data-edit-work-item-dialog]', '关闭')) === true);
  await waitFor(
    `document.querySelector('[data-edit-work-item-dialog][open]') === null`,
    8000,
    'copy dialog closed'
  );

  await openEdit(single.value.id);
  await setField('title', '单条已修改');
  await setField('project', projectB.value.id);
  await setField('importance', '5');
  await setField('urgency', '1');
  await setField('dueDate', '2026-12-31');
  await setField('description', '虚构描述');
  await setField('workLink', 'https://example.com/m1-01');
  check('a2.saveClick', (await clickByText('[data-edit-work-item-dialog]', '保存')) === true);
  await waitFor(
    `document.querySelector('[data-edit-outcome="success"]') !== null && document.body.innerText.includes('单条已修改')`,
    15000,
    'saved and list refreshed'
  );
  const saved = await directIpc('get_work_item', { id: single.value.id });
  check('a2.getTitle', saved.ok === true && saved.value.title === '单条已修改', saved.ok ? saved.value.title : saved.error);
  check('a2.getProject', saved.ok === true && saved.value.projectId === projectB.value.id);
  check('a2.getScores', saved.ok === true && saved.value.importance === 5 && saved.value.urgency === 1);
  check('a2.getDue', saved.ok === true && saved.value.dueDate === '2026-12-31');
  check('a2.getDescription', saved.ok === true && saved.value.description === '虚构描述');
  check('a2.getLink', saved.ok === true && saved.value.workLink === 'https://example.com/m1-01');
  check('a2.status', saved.ok === true && saved.value.lifecycleStatus === 'pending');
  const sibling = await directIpc('get_work_item', { id: copyA.id });
  check(
    'a2.siblingUntouched',
    sibling.ok === true &&
      sibling.value.title === '多项目副本工作' &&
      sibling.value.projectId === projectA.value.id &&
      sibling.value.lifecycleStatus === 'pending',
    sibling.ok ? sibling.value.title : sibling.error
  );
  await screenshot('pending-after-save.png');

  await openEdit(single.value.id);
  await setField('title', '   ');
  await setField('description', '失败时保留的描述');
  await setField('workLink', 'https://example.com/should-not-save');
  await evaluate(`(() => {
    const title = document.querySelector('[data-edit-field="title"]');
    title.dispatchEvent(new Event('blur', { bubbles: true }));
    title.dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
    return true;
  })()`);
  await sleep(200);
  dialog = await readDialog();
  check('a3.emptyHint', dialog.titleHint !== null && dialog.titleHint.includes('不能为空'), dialog.titleHint);
  check('a3.keptDescription', dialog.description === '失败时保留的描述', dialog.description);
  check('a3.keptLink', dialog.workLink === 'https://example.com/should-not-save', dialog.workLink);
  check('a3.saveBlocked', dialog.saveDisabled === true);
  const afterEmpty = await directIpc('get_work_item', { id: single.value.id });
  check(
    'a3.dbUnchangedAfterEmptyTitle',
    afterEmpty.ok === true &&
      afterEmpty.value.title === '单条已修改' &&
      afterEmpty.value.description === '虚构描述' &&
      afterEmpty.value.workLink === 'https://example.com/m1-01',
    afterEmpty.ok ? afterEmpty.value.title : afterEmpty.error
  );

  const archived = await directIpc('archive_project', { input: { id: projectA.value.id } });
  check('a3.archiveOtherProject', archived.ok === true, archived.ok ? '' : archived.error);
  const rejected = await directIpc('update_work_item', {
    input: {
      id: single.value.id,
      title: '不应写回的标题',
      projectId: projectA.value.id,
      importance: 9,
      urgency: 1,
      dueDate: '2026-02-31',
      description: '不应写回',
      workLink: 'https://example.com/rejected'
    }
  });
  check('a3.invalidRejected', rejected.ok === false, rejected.ok ? JSON.stringify(rejected.value) : rejected.error);
  const afterReject = await directIpc('get_work_item', { id: single.value.id });
  check(
    'a3.dbUnchangedAfterReject',
    afterReject.ok === true &&
      afterReject.value.title === '单条已修改' &&
      afterReject.value.projectId === projectB.value.id &&
      afterReject.value.importance === 5 &&
      afterReject.value.dueDate === '2026-12-31' &&
      afterReject.value.description === '虚构描述',
    afterReject.ok ? afterReject.value.title : afterReject.error
  );
  dialog = await readDialog();
  check('a3.dialogStillOpen', dialog.open === true && dialog.description === '失败时保留的描述', dialog.description);
  await screenshot('edit-validation.png');

  fs.writeFileSync(
    expectedPath,
    JSON.stringify(
      {
        id: single.value.id,
        title: '单条已修改',
        projectId: projectB.value.id,
        importance: 5,
        urgency: 1,
        dueDate: '2026-12-31',
        description: '虚构描述',
        workLink: 'https://example.com/m1-01',
        siblingId: copyB.id,
        siblingTitle: '多项目副本工作'
      },
      null,
      2
    ),
    'utf8'
  );
  writeReport();
} catch (error) {
  check('script.error', false, String(error && error.stack ? error.stack : error));
  try {
    await screenshot('failure.png');
  } catch {
    // 截图失败时保留已有检查结果。
  }
  writeReport();
} finally {
  socket.close();
}
