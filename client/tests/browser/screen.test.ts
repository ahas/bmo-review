import { afterAll, beforeAll, expect, test } from "bun:test";
import { existsSync } from "node:fs";

import { chromium } from "playwright-core";

import ko from "../../i18n/ko.json";
import { stoodUp } from "./host";
import { FILE, PROJECT, PROJECTS } from "./stand-in";

import type { Browser, Locator, Page, Route } from "playwright-core";
import type { Host } from "./host";

// What the code review screen must not lose a reader: written words are not thrown away unasked (`docs/screen.md`,
// 「Reviewing」), and a list that could not be read is read again by its button (「Loading」). Both run over the dev host
// relaying to a stand-in of the service, in the bundle's own Korean pack. Skipped where the browser build is not on
// the machine.

const ready = existsSync(chromium.executablePath());

const HOST_MS = 900_000;
const TEST_MS = 180_000;
// How long the screen is given to follow a read's end or a press, or to stand once its page is asked for.
const FOLLOWS_MS = 60_000;

const WIDE = { width: 1280, height: 800 };
const PHONE = { width: 360, height: 780 };
const SCREEN = `/code?project=${PROJECT}&path=${FILE}`;
// The layer's colour mode is read from this cookie, dark where none is set.
const SCHEME_COOKIE = "nuxt-color-mode";
// Where the screen asks for its projects, as the dev host relays it.
const PROJECTS_PATH = "/proxy/review/screen/projects";

type Viewport = { width: number; height: number };

let host: Host | null = null;
let browser: Browser;

beforeAll(async () => {
  if (!ready) return;

  host = await stoodUp();
  browser = await chromium.launch();

  // The first pages a dev host serves may reload themselves under the reader while it finds the packages the
  // screen imports; the screen is asked for once, until its code stands, before the tests read it.
  const page = await browser.newPage();

  await page.goto(`${host.address}${SCREEN}`);
  await lineNumbers(page).first().waitFor({ timeout: HOST_MS });
  await page.close();
}, HOST_MS);

afterAll(async () => {
  await browser?.close();
  await host?.down();
}, HOST_MS);

function lineNumbers(page: Page): Locator {
  return page.locator(".monaco-editor .margin .line-numbers");
}

/** The modal a narrow screen opens a chosen line's comment in, standing with its box. */
async function lineSheet(viewport: Viewport, scheme: "dark"): Promise<{ page: Page; dialog: Locator }> {
  const context = await browser.newContext({ viewport });
  const address = host?.address ?? "";

  await context.addCookies([{ name: SCHEME_COOKIE, value: scheme, url: address }]);

  const page = await context.newPage();

  await page.goto(`${address}${SCREEN}`);
  await lineNumbers(page).nth(1).click({ timeout: FOLLOWS_MS });
  await page.getByRole("button", { name: ko.code.action.add_comment, exact: true }).click({ timeout: FOLLOWS_MS });

  const dialog = page.getByRole("dialog");

  await dialog.locator("form textarea").waitFor({ timeout: FOLLOWS_MS });

  return { page, dialog };
}

async function closed(page: Page, dialogs: number): Promise<number> {
  await page.waitForFunction((count) => document.querySelectorAll("[role=dialog]").length === count, dialogs, { timeout: FOLLOWS_MS });

  return page.locator("[role=dialog]").count();
}

/** The screen at a wide width with one of its list reads, asked at `path`, answered by `answer`, and nothing else held back. */
async function screenWith(path: string, answer: (route: Route) => Promise<void>): Promise<Page> {
  const context = await browser.newContext({ viewport: WIDE });
  const page = await context.newPage();

  await page.route((url) => url.pathname === path, async (route) => await answer(route));
  await page.goto(`${host?.address ?? ""}/code`);

  return page;
}

function answered(body: unknown, status = 200): Parameters<Route["fulfill"]>[0] {
  return { status, contentType: "application/json", body: JSON.stringify(body) };
}

// Whether the place that reads under `name` still stands its loading display. Each place ends with its own read, and a region
// whose answer has landed stands it while another reads on, so a test names the place its own read was.
async function stillReading(page: Page, name: string): Promise<number> {
  return page.getByRole("status", { name, exact: true }).count();
}

// A list read answered as refusing until the test opens it to `then`, and to nothing before that: the caller's own retry of a
// refused call is refused the same way, so only the screen's read-again button can buy the second answer.
function refusingUntil(then: unknown): { answer: (route: Route) => Promise<void>; open: () => void } {
  let opened = false;

  return {
    answer: async (route) =>
      await route.fulfill(
        opened ? answered(then) : answered({ code: "upstream-failed", error: "the account service could not be asked which projects the reader reaches" }, 502)
      ),
    open: () => {
      opened = true;
    }
  };
}

/** The reason the screen says a list read refused, and the read-again button standing under it. */
function reason(page: Page): Locator {
  return page.locator("[role=alert]", { hasText: ko.code.error["upstream-failed"] });
}

function again(block: Locator): Locator {
  return block.getByRole("button", { name: ko.code.shared.action.refresh, exact: true });
}

test.skipIf(!ready)(
  "the modal closes at once with nothing written, and asks before throwing written words away",
  async () => {
    const untouched = await lineSheet(PHONE, "dark");

    await untouched.page.keyboard.press("Escape");
    expect(await closed(untouched.page, 0)).toBe(0);
    await untouched.page.context().close();

    const written = await lineSheet(PHONE, "dark");
    const words = written.dialog.locator("form textarea");

    await words.fill("x");
    await words.fill("");
    await written.page.keyboard.press("Escape");
    expect(await closed(written.page, 0)).toBe(0);
    await written.page.context().close();

    const kept = await lineSheet(PHONE, "dark");
    const address = kept.page.url();

    await kept.dialog.locator("form textarea").fill("x");
    await kept.page.keyboard.press("Escape");
    expect(await closed(kept.page, 2)).toBe(2);

    // Back answers the question as staying: the modal stays with its words, and the page where it was.
    await kept.page.goBack();
    expect(await closed(kept.page, 1)).toBe(1);
    expect(await kept.page.getByRole("dialog").locator("form textarea").inputValue()).toBe("x");
    expect(kept.page.url()).toBe(address);
    await kept.page.context().close();
  },
  TEST_MS
);

test.skipIf(!ready)(
  "the read-again button reads the projects again and the tree takes the place the display held",
  async () => {
    const list = refusingUntil({ items: PROJECTS, more: false });
    const page = await screenWith(PROJECTS_PATH, list.answer);

    await again(reason(page)).waitFor({ timeout: FOLLOWS_MS });
    list.open();
    await again(reason(page)).click({ timeout: FOLLOWS_MS });

    // The list answered on the second reading: the tree it makes room for stands where the display stood.
    await page.getByText(FILE, { exact: true }).first().waitFor({ timeout: FOLLOWS_MS });
    expect(await reason(page).count()).toBe(0);
    expect(await stillReading(page, ko.code.status.files_loading)).toBe(0);

    await page.context().close();
  },
  TEST_MS
);
