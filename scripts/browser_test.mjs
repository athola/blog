// Opens the site in a headless Chrome and checks that its scripts run: a content
// security policy or hydration error leaves dead buttons on pages that look fine.
//
// Usage: node scripts/browser_test.mjs URL
// Needs Node 22 and Chrome, whose path can be set in CHROME.
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const site = process.argv[2]?.replace(/\/$/, "");
if (!site) {
  console.error("usage: browser_test.mjs URL");
  process.exit(2);
}
const DEADLINE = 30_000;

const profile = mkdtempSync(join(tmpdir(), "browser-test-"));
const chrome = spawn(
  process.env.CHROME ?? "google-chrome",
  ["--headless=new", "--no-sandbox", "--disable-gpu", "--remote-debugging-port=0",
    `--user-data-dir=${profile}`, "about:blank"],
  { stdio: ["ignore", "ignore", "pipe"] },
);

/** The address that Chrome prints once it can be controlled. */
const debuggerAddress = new Promise((resolve, reject) => {
  let output = "";
  chrome.on("error", reject);
  chrome.on("exit", () => reject(new Error(`Chrome stopped: ${output}`)));
  chrome.stderr.on("data", (text) => {
    output += text;
    const found = output.match(/DevTools listening on ws:\/\/([^/]+)/);
    if (found) resolve(found[1]);
  });
  setTimeout(() => reject(new Error(`Chrome did not start: ${output}`)), DEADLINE);
});

const problems = [];
let send;

async function connect() {
  const pages = await (await fetch(`http://${await debuggerAddress}/json`)).json();
  const page = pages.find(({ type }) => type === "page");
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => {
    socket.onopen = resolve;
    socket.onerror = reject;
  });
  const waiting = new Map();
  let id = 0;
  send = (method, params = {}) =>
    new Promise((resolve, reject) => {
      waiting.set(++id, { resolve, reject });
      socket.send(JSON.stringify({ id, method, params }));
    });
  socket.onmessage = ({ data }) => {
    const { id, result, error, method, params } = JSON.parse(data);
    if (id) {
      const { resolve, reject } = waiting.get(id);
      waiting.delete(id);
      error ? reject(new Error(error.message)) : resolve(result);
    } else if (method === "Runtime.exceptionThrown") {
      const { text, exception } = params.exceptionDetails;
      problems.push(exception?.description ?? text);
    } else if (method === "Runtime.consoleAPICalled" && params.type === "error") {
      problems.push(params.args.map((arg) => arg.value ?? arg.description).join(" "));
    } else if (method === "Log.entryAdded" && params.entry.level === "error") {
      problems.push(`${params.entry.text} ${params.entry.url ?? ""}`);
    }
  };
  await Promise.all([send("Runtime.enable"), send("Log.enable"), send("Page.enable")]);
}

/** The value of an expression in the page. */
async function evaluate(expression) {
  const { result, exceptionDetails } = await send("Runtime.evaluate", {
    expression,
    awaitPromise: true,
    returnByValue: true,
  });
  if (exceptionDetails) {
    throw new Error(`${expression}: ${exceptionDetails.exception?.description}`);
  }
  return result.value;
}

async function until(what, expression) {
  const end = Date.now() + DEADLINE;
  while (Date.now() < end) {
    // Fails while the page is being replaced.
    if (await evaluate(expression).catch(() => false)) {
      console.log(`ok   ${what}`);
      return;
    }
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  const text = await evaluate("document.body.innerText.slice(0, 500)");
  throw new Error(`${what}: not within ${DEADLINE / 1000} seconds. The page says:\n${text}`);
}

async function open(path) {
  await send("Page.navigate", { url: site + path });
  await until(`${path} opens`, `location.pathname === ${JSON.stringify(path)}
    && document.readyState === "complete"`);
}

/** Clicks until it has an effect, because the scripts may not be ready yet. */
const clicking = (selector, effect) => `(async () => {
  document.querySelector(${JSON.stringify(selector)}).click();
  await new Promise((resolve) => setTimeout(resolve, 200));
  return ${effect};
})()`;

async function test() {
  await connect();

  await open("/");
  await evaluate("window.before = getComputedStyle(document.body).backgroundColor");
  await until("the theme switches", clicking(
    ".theme-switch",
    "getComputedStyle(document.body).backgroundColor !== window.before",
  ));

  await evaluate("window.samePage = true");
  await until("links change the page without loading it", clicking(
    `a[href="/about"]`,
    `location.pathname === "/about" && window.samePage && document.title.includes("About")
      && document.activeElement.id === "main-content"`,
  ));

  // Searching narrows the list with every letter and leaves the field alone.
  const type = (text) => evaluate(`(() => {
    const field = document.querySelector(".search input");
    field.focus();
    field.value = ${JSON.stringify(text)};
    field.dispatchEvent(new Event("input", { bubbles: true }));
  })()`);
  const count = `document.querySelector("main .count")?.innerText`;
  await type("zzz");
  await until("typing searches", `${count} === "No posts with “zzz”"
    && document.activeElement.matches(".search input")`);
  await type("");
  await until("the topics are listed", `document.querySelector('.topics a[href*="tag="]')`);
  await evaluate(`document.querySelector('.topics a[href*="tag="]').click()`);
  await until("a topic narrows the list", `${count}?.includes(" about ")`);
  await type("zzz");
  await until("a search covers every topic", `${count} === "No posts with “zzz”"`);
  await evaluate("history.back()");
  await until("going back leads to the topic", `${count}?.includes(" about ")`);
  if (problems.length) throw new Error("errors in the console");

  // The reader comes back to where they were, not to the top.
  await evaluate("document.querySelector('header a[href=\"/\"]').click()");
  await until("the home page has a post", `document.querySelector('main a[href^="/post/"]')`);
  await evaluate("scrollTo(0, document.body.scrollHeight); window.left = scrollY");
  if (!(await evaluate("window.left > 200"))) throw new Error("the home page is too short to scroll");
  await evaluate(`document.querySelector('main a[href^="/post/"]').click()`);
  await until("a post opens at the top", `location.pathname.startsWith("/post/")
    && document.querySelector("main .prose") && scrollY === 0`);
  await evaluate("history.back()");
  await until("going back keeps the place", `location.pathname === "/"
    && Math.abs(scrollY - window.left) < 100`);

  // By a link, because a form that is sent before the scripts are ready is sent
  // the plain way, which has its own test.
  await evaluate(`document.querySelector('a[href="/contact"]').click()`);
  await until("the contact page opens", `document.querySelector('[name="data[name]"]')`);
  await evaluate(`for (const [name, value] of Object.entries({
      name: "Ada", email: "ada@example", subject: "Hi", message: "Hi" })) {
    document.querySelector(\`[name="data[\${name}]"]\`).value = value;
  }`);
  await until("a bad address is explained", clicking(
    "main form button[type=submit]",
    `document.querySelector("main form [role=status]").innerText.includes("email address")
      && !location.search`,
  ));
  // The refusal itself is the one error expected here.
  const others = problems.filter((text) => !/status of 400.*\/api\/contact/.test(text));
  if (others.length) throw new Error("errors in the console");
}

try {
  await test();
} catch (error) {
  console.error(`FAIL ${error.message}`);
  for (const problem of problems) console.error(`console: ${problem}`);
  process.exitCode = 1;
} finally {
  chrome.removeAllListeners("exit");
  const stopped = new Promise((resolve) => chrome.on("exit", resolve));
  if (chrome.exitCode === null && chrome.kill()) await stopped;
  try {
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 });
  } catch (error) {
    // Chrome's helpers can outlive it and still write there.
    console.error(`could not remove ${profile}: ${error.code}`);
  }
}
process.exit();
