import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import type { HoldingsImportRow } from "./holdingsImport";
import holdingsImportTemplate from "./holdings-import-template.txt?raw";

export const isNative =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export class ApiError extends Error {
  status: number;
  code: string;
  captchaRequired: boolean;

  constructor(message: string, status: number, code = "", captchaRequired = false) {
    super(message);
    this.name = "Error";
    this.status = status;
    this.code = code;
    this.captchaRequired = captchaRequired;
  }
}

if (typeof window !== "undefined") {
  const url = new URL(window.location.href);
  if (url.searchParams.has("token")) {
    url.searchParams.delete("token");
    window.history.replaceState({}, "", `${url.pathname}${url.search}${url.hash}`);
  }
  window.localStorage.removeItem("funddesk.webToken");
}

const MUTATING_COMMANDS = new Set([
  "add_fund",
  "remove_fund",
  "set_holding",
  "save_settings",
  "save_menu_bar",
  "save_visible_columns",
  "reorder_columns",
  "move_fund",
  "set_groups",
  "move_detail_tab",
  "import_holdings",
  "restore_board_backup",
  "add_futures",
  "remove_futures",
  "reorder_futures"
]);

const DEVICE_ID_KEY = "funddesk.device.id.v1";
const DEVICE_COOKIE = "fd_device";
const DEVICE_ID_PATTERN = /^[A-Za-z0-9._:-]{8,128}$/;

function readCookie(name: string): string {
  if (typeof document === "undefined") return "";
  const prefix = `${name}=`;
  for (const part of document.cookie.split(";")) {
    const item = part.trim();
    if (!item.startsWith(prefix)) continue;
    try {
      return decodeURIComponent(item.slice(prefix.length));
    } catch {
      return "";
    }
  }
  return "";
}

function writeCookie(name: string, value: string) {
  if (typeof document === "undefined") return;
  const secure = window.location.protocol === "https:" ? "; Secure" : "";
  document.cookie = `${name}=${encodeURIComponent(value)}; Path=/; Max-Age=63072000; SameSite=Lax${secure}`;
}

function createDeviceId(): string {
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  if (typeof crypto !== "undefined" && typeof crypto.getRandomValues === "function") {
    const bytes = crypto.getRandomValues(new Uint8Array(16));
    return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  }
  return `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}-${Math.random().toString(36).slice(2)}`;
}

export function getDeviceId(): string {
  if (typeof window === "undefined") return "";
  let stored = "";
  try {
    stored = window.localStorage.getItem(DEVICE_ID_KEY) ?? "";
  } catch {
    stored = "";
  }
  const cookie = readCookie(DEVICE_COOKIE);
  let value = DEVICE_ID_PATTERN.test(stored) ? stored : "";
  if (!value && DEVICE_ID_PATTERN.test(cookie)) value = cookie;
  if (!value) value = createDeviceId();
  if (value !== stored) {
    try {
      window.localStorage.setItem(DEVICE_ID_KEY, value);
    } catch {
      // 隐私模式下可能禁止 localStorage，Cookie 仍然可以保持标识。
    }
  }
  if (cookie !== value) writeCookie(DEVICE_COOKIE, value);
  return value;
}

type UserAgentDataLike = {
  platform?: string;
  getHighEntropyValues?: (hints: string[]) => Promise<{
    model?: string;
    platformVersion?: string;
  }>;
};

type DetectedDevice = {
  model: string;
  osName: string;
  osVersion: string;
};

let cachedDeviceHeaders: Record<string, string> | null = null;

function headerSafe(value: string, maxLength = 80): string {
  return value.replace(/[^\x20-\x7e]/g, "").trim().slice(0, maxLength);
}

function detectWebDevice(): DetectedDevice {
  if (typeof navigator === "undefined") {
    return { model: "", osName: "", osVersion: "" };
  }
  const ua = navigator.userAgent || "";
  if (/iPhone/i.test(ua) || /iPad/i.test(ua)) {
    const model = /iPad/i.test(ua) ? "iPad" : "iPhone";
    const version = ua.match(/(?:iPhone|iPad).*?OS\s+([\d_]+)/i)?.[1]?.replace(/_/g, ".") ?? "";
    return { model, osName: "iOS", osVersion: version };
  }
  const android = ua.match(/Android\s+([\d.]+)(?:;\s*([^;)]+?)(?:\s+Build\/|\)))/i);
  if (android) {
    const rawModel = (android[2] ?? "").trim();
    const model = /^(K|wv|wv.*)$/i.test(rawModel) ? "" : rawModel;
    return { model, osName: "Android", osVersion: android[1] ?? "" };
  }
  const windows = ua.match(/Windows NT\s+([\d.]+)/i);
  if (windows) {
    return { model: "PC", osName: "Windows", osVersion: windows[1] ?? "" };
  }
  const mac = ua.match(/Mac OS X\s+([\d_]+)/i);
  if (mac) {
    return {
      model: "Mac",
      osName: "macOS",
      osVersion: (mac[1] ?? "").replace(/_/g, ".")
    };
  }
  if (/Linux/i.test(ua)) {
    return { model: "Linux", osName: "Linux", osVersion: "" };
  }
  return { model: "", osName: "", osVersion: "" };
}

function getDeviceInfoHeaders(): Record<string, string> {
  if (typeof navigator === "undefined") return {};
  if (cachedDeviceHeaders) return cachedDeviceHeaders;
  const detected = detectWebDevice();
  const headers: Record<string, string> = { "X-App-Version": "web" };
  if (detected.model) headers["X-Device-Model"] = headerSafe(detected.model);
  if (detected.osName) headers["X-OS-Name"] = headerSafe(detected.osName, 32);
  if (detected.osVersion) headers["X-OS-Version"] = headerSafe(detected.osVersion, 32);
  cachedDeviceHeaders = headers;
  const userAgentData = (navigator as Navigator & { userAgentData?: UserAgentDataLike })
    .userAgentData;
  if (userAgentData?.getHighEntropyValues) {
    void userAgentData
      .getHighEntropyValues(["model", "platformVersion"])
      .then((values) => {
        if (values.model) {
          const model = headerSafe(values.model);
          if (model) headers["X-Device-Model"] = model;
        }
        if (values.platformVersion && headers["X-OS-Name"] === "Android") {
          const version = headerSafe(values.platformVersion, 32);
          if (version) headers["X-OS-Version"] = version;
        }
      })
      .catch(() => {
        // 浏览器不允许读取高熵设备信息时，继续使用 UA 中的近似值。
      });
  }
  return headers;
}

function notifyUnauthorized(message?: string) {
  if (typeof window === "undefined") return;
  window.dispatchEvent(
    new CustomEvent("funddesk:unauthorized", {
      detail: message ? { message } : undefined
    })
  );
}

function handleForbidden(text: string) {
  if (text.includes("账号已停用") || text.includes("设备已被停用")) {
    notifyUnauthorized(text);
  }
}

const DEFAULT_WEB_TIMEOUT_MS = 15_000;
const DEFAULT_INVOKE_TIMEOUT_MS = 30_000;
const AUTH_ME_TIMEOUT_MS = 10_000;

// 弱网或网络切换时浏览器可能很久不返回，给请求加上限时，避免启动页一直转圈。
async function fetchWithTimeout(
  input: string,
  init: RequestInit,
  timeoutMs: number
): Promise<Response> {
  if (!(timeoutMs > 0) || typeof AbortController === "undefined") {
    return fetch(input, init);
  }
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    return await fetch(input, { ...init, signal: controller.signal });
  } catch (error) {
    if (controller.signal.aborted) {
      throw new Error("请求超时，请稍后重试");
    }
    throw error;
  } finally {
    clearTimeout(timer);
  }
}

async function invoke<T>(
  cmd: string,
  args?: Record<string, unknown>,
  timeoutMs = DEFAULT_INVOKE_TIMEOUT_MS
): Promise<T> {
  if (isNative) return tauriInvoke<T>(cmd, args);
  const body = JSON.stringify({ cmd, args: args ?? {} });
  const response = await fetchWithTimeout("/api/invoke", {
    method: "POST",
    credentials: "same-origin",
    headers: {
      "Content-Type": "application/json",
      "X-Requested-With": "FundDesk",
      "X-Device-Id": getDeviceId(),
      ...getDeviceInfoHeaders()
    },
    body
  }, timeoutMs);
  const text = await response.text();
  if (!response.ok) {
    if (response.status === 401) notifyUnauthorized();
    if (response.status === 403) {
      if (text.includes("修改密码")) {
        window.dispatchEvent(new Event("funddesk:password-change"));
      } else {
        handleForbidden(text);
      }
    }
    throw new ApiError(text || `请求失败（${response.status}）`, response.status);
  }
  if (MUTATING_COMMANDS.has(cmd)) {
    window.dispatchEvent(new Event("funddesk:dirty"));
  }
  return (text ? JSON.parse(text) : undefined) as T;
}

async function webRequest<T>(
  path: string,
  init: RequestInit = {},
  timeoutMs = DEFAULT_WEB_TIMEOUT_MS
): Promise<T> {
  const response = await fetchWithTimeout(path, {
    ...init,
    credentials: "same-origin",
    headers: {
      "X-Requested-With": "FundDesk",
      "X-Device-Id": getDeviceId(),
      ...getDeviceInfoHeaders(),
      ...(init.body ? { "Content-Type": "application/json" } : {}),
      ...(init.headers ?? {})
    }
  }, timeoutMs);
  const text = await response.text();
  let data: Record<string, unknown> = {};
  if (text) {
    try {
      data = JSON.parse(text) as Record<string, unknown>;
    } catch {
      data = { message: text };
    }
  }
  if (!response.ok) {
    if (response.status === 401) notifyUnauthorized();
    if (response.status === 403) handleForbidden(String(data.message || text));
    throw new ApiError(
      String(data.message || `请求失败（${response.status}）`),
      response.status,
      String(data.code || ""),
      Boolean(data.captchaRequired)
    );
  }
  return data as T;
}

function downloadBlob(filename: string, blob: Blob) {
  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = filename;
  document.body.appendChild(anchor);
  anchor.click();
  anchor.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}

function downloadText(filename: string, text: string, type = "application/json") {
  downloadBlob(filename, new Blob([text], { type }));
}

function legacyCopyText(text: string) {
  const area = document.createElement("textarea");
  area.value = text;
  area.setAttribute("readonly", "");
  area.style.position = "fixed";
  area.style.top = "-1000px";
  area.style.opacity = "0";
  document.body.appendChild(area);
  area.select();
  area.setSelectionRange(0, text.length);
  let ok = false;
  try {
    ok = document.execCommand("copy");
  } catch {
    ok = false;
  }
  area.remove();
  return ok;
}

export function copyText(text: string): Promise<boolean> {
  if (navigator.clipboard?.writeText) {
    return navigator.clipboard.writeText(text).then(() => true, () => legacyCopyText(text));
  }
  return Promise.resolve(legacyCopyText(text));
}

function downloadBase64(filename: string, data: string, type = "image/png") {
  const binary = atob(data.replace(/\s+/g, ""));
  const bytes = new Uint8Array(binary.length);
  for (let index = 0; index < binary.length; index += 1) {
    bytes[index] = binary.charCodeAt(index);
  }
  downloadBlob(filename, new Blob([bytes], { type }));
}

function pickTextFile(accept: string, maxBytes: number): Promise<string | null> {
  return new Promise((resolve, reject) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = accept;
    input.style.display = "none";
    document.body.appendChild(input);
    let settled = false;
    const finish = (value: string | null) => {
      if (settled) return;
      settled = true;
      input.remove();
      resolve(value);
    };
    input.addEventListener("change", () => {
      const file = input.files?.[0];
      if (!file) {
        finish(null);
        return;
      }
      if (file.size > maxBytes) {
        input.remove();
        reject(new Error(`文件超过 ${Math.round(maxBytes / 1024 / 1024)} MB。`));
        return;
      }
      file
        .text()
        .then(finish)
        .catch((error) => {
          input.remove();
          reject(error);
        });
    });
    window.addEventListener(
      "focus",
      () => {
        window.setTimeout(() => {
          if (!input.files?.length) finish(null);
        }, 600);
      },
      { once: true }
    );
    input.click();
  });
}

export type FundRow = {
  code: string;
  name: string;
  kind: string;
  groups: string[];
  shares?: number;
  cost?: number;
  value?: number;
  profit?: number;
  profitRate?: number;
  nav?: number;
  navDay?: string;
  navRate?: number;
  navAnnualizedRate?: number;
  estimateValue?: number;
  estimateRate?: number;
  estimateTime?: string;
  estimateTimestamp?: number;
  estimateMarketDay?: string;
  estimateBaseDay?: string;
  estimateSource?: string;
  estimateFresh: boolean;
  dayProfit?: number;
  dayProfitDay?: string;
  exclusion?: string;
  hasObservation: boolean;
  observationDay?: string;
  macdScore?: number;
  macdGrade?: string;
  macdRecommendation?: string;
  redTotal?: number;
  redLevel?: string;
  redAdvice?: string;
};

export type Exclusion = { reason: string; count: number };
export type EstimateHealth = {
  marketClosure: "weekend" | "holiday" | null;
  afterClose: boolean;
  trading: boolean;
  navFailedCount: number;
  freshCount: number;
  staleCount: number;
  failedCount: number;
  missingCount: number;
};

export type Summary = {
  value?: number;
  dayProfit?: number;
  dayProfitDay?: string;
  estimated?: number;
  published?: number;
  profit?: number;
  holdingCount: number;
  coveredCount: number;
  totalCost?: number;
  costCount: number;
  profitCount: number;
  profitRate?: number;
  estimatedCount: number;
  publishedCount: number;
  missingCount: number;
  coverage?: number;
  exclusions: Exclusion[];
  estimateHealth: EstimateHealth;
};

export type MenuBarItem = "points" | "rate" | "change" | "dayProfit";

export type BoardView = {
  rows: FundRow[];
  summary: Summary;
  counts: { all: number; holding: number; macd: number; red: number; snapshots: number };
  settings: {
    theme: string;
    refreshInterval: number;
    menuBarVisible: boolean;
    menuBarItems: MenuBarItem[];
  };
  columns: string[];
  visibleColumns: string[];
  detailTabs: string[];
  dataDir: string;
  updatedAt: string;
};

export type BoardBackupPreview = {
  text: string;
  funds: number;
  includesSettings: boolean;
  includesSnapshots: boolean;
};

export type Bootstrap = {
  board: BoardView;
  platform: string;
  trayMode: string;
};

export type IndexQuote = {
  index: string;
  value: number;
  previousClose?: number;
  open?: number;
  high?: number;
  low?: number;
  change: number;
  rate: number;
  timestamp: string;
  turnover?: number;
  volume?: number;
  amount?: number;
};

export type PlotPoint = { time: number; value: number };

export type IndexTrend = {
  session: {
    time_zone: string;
    time_zone_label: string;
    windows: { start_minute: number; end_minute: number }[];
    axis_marks: { position: number; title: string }[];
  };
  source: string;
  points: PlotPoint[];
  previousClose?: number;
  volumes?: PlotPoint[];
};

export type IndexBar = {
  day: string;
  open: number;
  high: number;
  low: number;
  close: number;
  volume?: number;
  amount?: number;
};

export type IndexHistorySeries = {
  bars: IndexBar[];
  source: string;
  interval: string;
};

export type Nav = {
  day: string;
  value: number;
  rate?: number;
  annualizedRate?: number;
  cumulativeValue?: number;
  source: string;
};

export type Estimate = {
  timestamp: number;
  marketDay: string;
  baseDay?: string;
  value: number;
  percent: number;
};

export type Snapshot = {
  history: Nav[];
  estimate?: Estimate;
  estimateSource?: string;
  navCheckedAt?: number;
  estimateCheckedAt?: number;
  estimateAvailable?: boolean;
};

export type PeriodResult = {
  period: string;
  rate: number;
  rank?: string;
  sample?: string;
};

export type FundProfile = {
  category?: string;
  company?: string;
  managerNames?: string;
  size?: number;
  cumulativeNav?: number;
  subscription?: string;
  redemption?: string;
  originalFee?: string;
  purchaseFee?: string;
  recent: PeriodResult[];
};

export type FundFeeSource = "purchase" | "original";

/** 公开申购费率（用于定投「预计费率」默认预填）。 */
export type FundFeeRate = {
  code: string;
  /** 公开优惠申购费率原文，例如 "0.12%"。 */
  purchaseFee?: string;
  /** 基金公司原申购费率原文，例如 "1.20%"。 */
  originalFee?: string;
  /** 可直接填入定投预计费率的小数比率，例如 "0.0012"；无公开费率时缺省。 */
  feeRate?: string;
  /** feeRate 采用的费率来源。 */
  feeSource?: FundFeeSource;
};

export type DisclosureHolding = {
  code: string;
  name: string;
  type: string;
  weight: number;
  change?: string;
  stockMarket?: string;
};

export type FundDisclosure = {
  reportDay?: string;
  targetCode?: string;
  targetName?: string;
  holdings: DisclosureHolding[];
};

export type FundManager = {
  id: string;
  name: string;
  since?: string;
  education?: string;
  resume?: string;
};

export type ObservationMetric = {
  key: string;
  label: string;
  value: string;
  note?: string;
};

export type ObservationPoint = { day: string; value: number };

export type MacdRating = {
  score?: number;
  grade: string;
  recommendation: string;
  fee8?: number;
  scoreParts?: { label: string; points: number; maximum: number }[];
  reasons: string[];
};

export type ValuationAnchor = {
  key: string;
  name: string;
  value: string;
  score: number;
  label: string;
  rule?: string;
};

export type RedValuation = {
  total: number;
  maximum: number;
  level: string;
  levelDescription?: string;
  advice: string;
  anchors: ValuationAnchor[];
  oneYearPercentile?: number;
  oneYearHigh?: number;
  oneYearLow?: number;
  oneYearReturn?: number;
  fromHigh?: number;
  relativeDifference?: number;
  relativeLabel?: string;
  relativeAdvice?: string;
};

export type RedPercentiles = {
  oneYear?: number;
  fiveYear?: number;
  tenYear?: number;
};

export type RedIndexPoint = {
  day: string;
  close: number;
  pe?: number;
  spread?: number;
};

export type RedIndexRsiPoint = {
  day: string;
  close: number;
  rsi: number;
  provisional: boolean;
};

export type RedIndexRsiSignal = {
  day: string;
  action: "layout" | "takeProfit";
  rsi: number;
};

export type RedIndexRsiBacktest = {
  start: string;
  end: string;
  priceOnly: boolean;
  annualized: number;
  buyHoldAnnualized: number;
  maxDrawdown: number;
  buyHoldMaxDrawdown: number;
  rounds: number;
  winRate: number;
  timeInMarket: number;
  openPosition: boolean;
  openReturn?: number;
};

export type RedIndexValuation = {
  code: string;
  name: string;
  asOf: string;
  historyStart: string;
  tenYearComplete: boolean;
  close?: number;
  changePct?: number;
  pe?: number;
  pb?: number;
  pbPercentile?: number;
  dividendYield?: number;
  spread?: number;
  bondYield?: number;
  pePercentiles: RedPercentiles;
  spreadPercentiles: RedPercentiles;
  ma250Deviation?: number;
  ma250Percentile?: number;
  pricePosition?: number;
  pricePositionPercentile?: number;
  return52w?: number;
  drawdown52w?: number;
  high52w?: number;
  low52w?: number;
  temperature?: number;
  temperatureLabel: string;
  temperatureCoverage: number;
  pbSource?: string;
  dividendSource?: string;
  rsi?: number;
  rsiAsOf?: string;
  rsiZone?: "layout" | "neutral" | "takeProfit";
  rsiProvisional?: boolean;
  rsiHistory?: RedIndexRsiPoint[];
  rsiSignals?: RedIndexRsiSignal[];
  rsiBacktest?: RedIndexRsiBacktest;
  history: RedIndexPoint[];
};

export type RedIndexBoard = {
  asOf: string;
  updatedAt: string;
  bondYield?: number;
  source: string;
  indices: RedIndexValuation[];
  warnings: string[];
};

export type RedIndexPosterAssets = {
  name: string;
  code: string;
  day: string;
  cover: string;
  template?: string;
};

export type RedIndexPosterBatch = {
  folder: string;
  files: string[];
};

export type FundObservation = {
  updatedDay: string;
  source: string;
  metrics: ObservationMetric[];
  series?: ObservationPoint[];
  macd?: MacdRating;
  valuation?: RedValuation;
};

export type ManagerTenure = {
  name: string;
  since?: string;
  end?: string;
  rate?: number;
};

export type TemperatureReading = {
  temperature: number;
  navDay: string;
  windowStart: string;
  rate: number;
  fromHigh: number;
  source: string;
};

export type TemperatureCard = {
  expectedDay: string;
  reading: TemperatureReading | null;
  message: string | null;
};

export type TemperatureAssets = {
  code: string;
  name: string;
  day: string;
  cover: string;
  video: boolean;
  secondsPerScene: number;
};

export type TemperatureVideoCard = Pick<TemperatureAssets, "code" | "name" | "day" | "cover">;

export type FundDetail = {
  code: string;
  name: string;
  kind: string;
  snapshot: Snapshot;
  history?: {
    navs: Nav[];
    accumulated: PlotPoint[];
    degraded?: boolean;
    degradationNote?: string;
  };
  returns: Record<string, PlotPoint[]>;
  estimateSeries: Estimate[];
  estimateSource?: string;
  estimateFailed: boolean;
  stockQuotes: Record<string, StockQuote>;
  stockQuoteFailed: boolean;
  profile?: FundProfile;
  disclosure?: FundDisclosure;
  managers?: { current: FundManager[]; tenures: ManagerTenure[] };
  observation?: FundObservation;
  /** 主题名称，例如「半导体」；非主题基金不返回。 */
  theme?: string;
  errors: string[];
};

export type ThemeNewsItem = {
  title: string;
  source: string;
  /** 发布时间，格式 YYYY-MM-DD HH:MM:SS。 */
  publishedAt: string;
  summary: string;
  url: string;
  /** 消息面归类：政策 / 价格 / 业绩 / 资金 / 机构。 */
  tag?: string;
};

export type ThemeNews = {
  theme: string;
  keyword: string;
  items: ThemeNewsItem[];
  /** 刷新失败但回退了缓存结果。 */
  refreshFailed: boolean;
};

export type StockQuote = {
  rate: number;
  time: number;
};

export type StockHistory = {
  adjusted: boolean;
  prices: Nav[];
};

export type StockHistoryRange = "recent" | "fiveYears" | "all";

export type MarketBreadth = {
  turnover: number;
  advancing?: number;
  flat?: number;
  declining?: number;
  asOf?: number;
  source: string;
};

export type MarketFlow = {
  time: number;
  main: number;
  small: number;
  medium: number;
  large: number;
  huge: number;
};

export type MarketCenter = {
  breadth?: MarketBreadth;
  flows?: { points: MarketFlow[]; intraday: boolean; source?: string };
  sectors?: { code: string; name: string; amount: number }[];
  errors: string[];
};

export type NationalTeamDay = {
  day: string;
  /** 样本 ETF 当日净申购估算合计（元）。 */
  netInflow: number;
  fundCount: number;
  complete: boolean;
};

export type NationalTeamFund = {
  code: string;
  name: string;
  index: string;
  exchange: string;
  shares?: number | null;
  shareDelta?: number | null;
  nav?: number | null;
  netInflow?: number | null;
  fiveDay?: number | null;
  twentyDay?: number | null;
  firstDay?: string | null;
};

export type NationalTeam = {
  asOf?: string | null;
  complete: boolean;
  pending: boolean;
  updatedAt: string;
  sampleCount: number;
  coveredCount: number;
  latest?: NationalTeamDay | null;
  fiveDay?: number | null;
  twentyDay?: number | null;
  sixtyDay?: number | null;
  trend: NationalTeamDay[];
  funds: NationalTeamFund[];
  sources: string[];
  notes: string[];
  errors: string[];
};

export type FuturesQuote = {
  instrument: string;
  title?: string;
  kind?: string;
  builtin?: boolean;
  price: number;
  reference?: number;
  time: number;
  open?: number;
  high?: number;
  low?: number;
  openInterest?: number;
};

export type FuturesSuggestion = {
  symbol: string;
  title: string;
  kind: string;
};

export type Candle = {
  day: number;
  open: number;
  high: number;
  low: number;
  close: number;
};

export type FuturesDetail = {
  instrument: string;
  title: string;
  quote?: FuturesQuote;
  intraday?: { reference?: number; points: PlotPoint[]; averages?: PlotPoint[] };
  daily: Candle[];
  weekly: Candle[];
  monthly: Candle[];
  five?: {
    sessions: { day: number; prices: number[] }[];
    isMinuteSeries: boolean;
    reference?: number;
  };
  errors: string[];
};

export type FuturesIntraday = {
  reference?: number;
  points: PlotPoint[];
  averages?: PlotPoint[];
  sessionEnd?: number;
};

export type IndexRefresh = {
  quotes: IndexQuote[];
  checkedAt: string | null;
  failed: boolean;
  incomplete: boolean;
};

export type AuthUser = {
  id: number;
  phoneMasked: string;
  mustChangePassword: boolean;
  status: number;
  createdAt: string;
  lastLoginAt: string | null;
  lastSyncAt: string | null;
};

export type SyncStatus = {
  version: number;
  syncedAt: string | null;
  syncedAtUnix: number | null;
  dirty: boolean;
  funds: number;
  bytes: number;
  snapshotCount: number;
};

export type AuthPayload = {
  user: AuthUser;
  sync: SyncStatus;
  mustChangePassword: boolean;
};

export type RegistrationMode = "invite" | "open" | "closed";

export type AuthConfig = {
  registrationMode: RegistrationMode;
};

export type SyncDraft = {
  text: string;
  version: number;
  dirty: boolean;
  savedAt: string;
  funds: number;
};

export type CloudBackup = {
  version: number;
  bytes: number;
  createdAt: string;
};

export type CloudBackupFundPreview = {
  code: string;
  name: string;
  shares: string | null;
  costPerShare: string | null;
  groups: Array<"macd" | "red">;
};

export type CloudBackupPreview = {
  version: number;
  createdAt: string;
  bytes: number;
  funds: number;
  holdingFunds: number;
  futures: { symbol: string; title: string }[];
  items: CloudBackupFundPreview[];
};

type HoldingsImportResult = {
  board: BoardView;
  report: { added: number; updated: number; unchanged: number };
};

export type SipCapability = {
  buildEnabled: boolean;
  entryEnabled: boolean;
  existingAccess: boolean;
};

export type SipScheduleFrequency = "daily" | "weekly" | "biweekly" | "monthly";
export type SipPlanStatus = "active" | "paused" | "stopped";
export type SipBatchStatus = "pending" | "applied" | "skipped" | "reversed";

export type SipScheduleView = {
  frequency: SipScheduleFrequency;
  weekday: number | null;
  day: number | null;
  startDate: string;
  endDate: string | null;
};

export type SipPlanVersionView = {
  version: number;
  effectiveFrom: string;
  amount: string;
  feeRate: string;
  schedule: SipScheduleView;
};

export type SipStatusChangeView = {
  effectiveFrom: string;
  status: SipPlanStatus;
};

export type SipPlanView = {
  planId: string;
  fundCode: string;
  revision: number;
  status: SipPlanStatus;
  confirmedThrough: string | null;
  version: number;
  effectiveFrom: string;
  amount: string;
  feeRate: string;
  schedule: SipScheduleView;
  versions: SipPlanVersionView[];
  statusChanges: SipStatusChangeView[];
  createdAt: string;
  updatedAt: string;
};

export type SipNextExecutionView = {
  effectiveDate: string;
  scheduledDates: string[];
  planVersion: number;
  amount: string;
  feeRate: string;
};

export type SipHoldingProjectionView = {
  shares: string;
  costBasis: string | null;
  costPerShare: string | null;
};

export type SipManualView = {
  shares: string;
  costBasis: string | null;
  watermark: number;
};

export type SipHoldingView = {
  fundCode: string;
  shares: string;
  costBasis: string | null;
  costPerShare: string | null;
  costIncomplete: boolean;
  accountWatermark: number;
  manual: SipManualView;
};

export type SipLatestBatchView = {
  effectiveDate: string;
  status: SipBatchStatus;
  appliedAt: string | null;
};

export type SipPlanListItem = SipPlanView & {
  nextExecution: SipNextExecutionView | null;
  latestBatch: SipLatestBatchView | null;
};

export type SipPlanListResponse = {
  asOfDate: string;
  plans: SipPlanListItem[];
};

export type SipPlanDetailResponse = {
  asOfDate: string;
  plan: SipPlanView;
  nextExecution: SipNextExecutionView | null;
  holding: SipHoldingView;
};

export type SipPostingView = {
  navDate: string;
  nav: string;
  navSource: string | null;
  amount: string;
  feeRate: string;
  shares: string;
  costBasisDelta: string;
};

export type SipBatchView = {
  effectiveDate: string;
  scheduledDates: string[];
  status: SipBatchStatus;
  sequence: number | null;
  absorbed: boolean;
  planVersion: number;
  calendarVersion: number;
  plannedAmount: string;
  plannedFeeRate: string;
  posting: SipPostingView | null;
  holdingBefore: SipHoldingProjectionView | null;
  holdingAfter: SipHoldingProjectionView | null;
  appliedAt: string | null;
  createdAt: string;
  updatedAt: string;
};

export type SipBatchesResponse = {
  asOfDate: string;
  planId: string;
  fundCode: string;
  batches: SipBatchView[];
  hasMore: boolean;
  nextBefore: string | null;
  holding: SipHoldingView;
};

export type SipBatchDetailResponse = {
  asOfDate: string;
  planId: string;
  fundCode: string;
  batch: SipBatchView;
  holding: SipHoldingView;
};

export type SipCreatePlanRequest = {
  fundCode: string;
  amount: string;
  feeRate?: string;
  schedule: SipScheduleView;
};

export type SipPlanPreviewResponse = {
  asOfDate: string;
  nextExecution: SipNextExecutionView | null;
};

export type SipEditScheduleRequest = {
  frequency: SipScheduleFrequency;
  weekday: number | null;
  day: number | null;
  startDate: string | null;
  endDate: string | null;
};

export type SipRevisePlanRequest = {
  expectedRevision: number;
  effectiveFrom: string;
  amount: string;
  feeRate?: string;
  schedule: SipEditScheduleRequest;
};

export type SipStatusChangeRequest = {
  expectedRevision: number;
  effectiveFrom?: string;
};

export type SipBatchActionResponse = {
  asOfDate: string;
  planId: string;
  fundCode: string;
  changed: boolean;
  batch: SipBatchView;
  holding: SipHoldingView;
};

/** 校准"当前总持仓"：份额为支付宝/基金公司显示的总份额，成本基数可留空。 */
export type SipTotalHoldingRequest = {
  shares: string;
  costBasis?: string;
};

export type SipTotalHoldingResponse = {
  asOfDate: string;
  fundCode: string;
  changed: boolean;
  settledWatermark: number;
  previousManualWatermark: number;
  absorbedAppliedBatches: number;
  holding: SipHoldingView;
  cacheWarning?: string;
};

export const authApi = {
  captcha: (purpose: "login" | "register" = "login") =>
    isNative
      ? Promise.reject(new Error("仅网页版需要登录"))
      : webRequest<{ ticket: string; image: string }>(`/api/auth/captcha?purpose=${purpose}`),
  config: () =>
    isNative
      ? Promise.resolve<AuthConfig>({ registrationMode: "open" })
      : webRequest<AuthConfig>("/api/auth/config", { cache: "no-store" }),
  me: () =>
    isNative
      ? Promise.reject(new Error("仅网页版需要登录"))
      : webRequest<AuthPayload>("/api/auth/me", {}, AUTH_ME_TIMEOUT_MS),
  register: (payload: {
    phone: string;
    password: string;
    inviteCode: string;
    captchaTicket: string;
    captcha: string;
    consentVersion: string;
  }) =>
    webRequest<AuthPayload>("/api/auth/register", {
      method: "POST",
      body: JSON.stringify(payload)
    }),
  login: (payload: {
    phone: string;
    password: string;
    captchaTicket?: string;
    captcha?: string;
  }) =>
    webRequest<AuthPayload>("/api/auth/login", {
      method: "POST",
      body: JSON.stringify(payload)
    }),
  logout: () => webRequest<void>("/api/auth/logout", { method: "POST" }),
  logoutAll: () => webRequest<void>("/api/auth/logout-all", { method: "POST" }),
  changePassword: (currentPassword: string, newPassword: string) =>
    webRequest<AuthPayload>("/api/auth/password", {
      method: "POST",
      body: JSON.stringify({ currentPassword, newPassword })
    }),
  syncStatus: () =>
    webRequest<{ sync: SyncStatus }>("/api/sync/status"),
  syncDraft: () => webRequest<SyncDraft>("/api/sync/draft"),
  syncSnapshots: () =>
    webRequest<{ snapshots: CloudBackup[] }>("/api/sync/snapshots", { cache: "no-store" }),
  syncSnapshotPreview: (version: number) =>
    webRequest<CloudBackupPreview>(`/api/sync/snapshots/preview?version=${version}`, {
      cache: "no-store"
    }),
  syncSnapshotRestore: (version: number, baseVersion: number) =>
    webRequest<{
      board: BoardView;
      sync: SyncStatus;
      restoredVersion: number;
      savedVersion: number;
    }>("/api/sync/snapshots/restore", {
      method: "POST",
      body: JSON.stringify({ version, baseVersion })
    }),
  syncRestore: (text: string, baseVersion: number, force = false) =>
    webRequest<{ board: BoardView; sync: SyncStatus }>("/api/sync/restore", {
      method: "POST",
      body: JSON.stringify({ text, baseVersion, force })
    }),
  syncUpload: (baseVersion: number, draft = "", force = false) =>
    webRequest<{ sync: SyncStatus }>("/api/sync/upload", {
      method: "POST",
      body: JSON.stringify({ baseVersion, draft, force })
    }),
  syncDownload: () =>
    webRequest<{ board: BoardView; sync: SyncStatus }>("/api/sync/download", {
      method: "POST"
    })
};

export const sipApi = {
  capability: () =>
    webRequest<SipCapability>("/api/sip/capability", { cache: "no-store" }),
  plans: () =>
    webRequest<SipPlanListResponse>("/api/sip/plans", { cache: "no-store" }),
  plan: (planId: string) =>
    webRequest<SipPlanDetailResponse>(
      `/api/sip/plans/${encodeURIComponent(planId)}`,
      { cache: "no-store" }
    ),
  batches: (
    planId: string,
    options: { limit?: number; before?: string | null } = {}
  ) => {
    const params = new URLSearchParams();
    params.set("limit", String(options.limit ?? 20));
    if (options.before) params.set("before", options.before);
    return webRequest<SipBatchesResponse>(
      `/api/sip/plans/${encodeURIComponent(planId)}/batches?${params.toString()}`,
      { cache: "no-store" }
    );
  },
  batch: (planId: string, effectiveDate: string) =>
    webRequest<SipBatchDetailResponse>(
      `/api/sip/plans/${encodeURIComponent(planId)}/batches/${encodeURIComponent(effectiveDate)}`,
      { cache: "no-store" }
    ),
  preview: (payload: SipCreatePlanRequest) =>
    webRequest<SipPlanPreviewResponse>("/api/sip/plans/preview", {
      method: "POST",
      body: JSON.stringify(payload),
      cache: "no-store"
    }),
  createPlan: (payload: SipCreatePlanRequest, idempotencyKey: string) =>
    webRequest<SipPlanDetailResponse>("/api/sip/plans", {
      method: "POST",
      headers: { "Idempotency-Key": idempotencyKey },
      body: JSON.stringify(payload),
      cache: "no-store"
    }),
  revisePlan: (planId: string, payload: SipRevisePlanRequest) =>
    webRequest<SipPlanDetailResponse>(
      `/api/sip/plans/${encodeURIComponent(planId)}/versions`,
      {
        method: "POST",
        body: JSON.stringify(payload),
        cache: "no-store"
      }
    ),
  pausePlan: (planId: string, payload: SipStatusChangeRequest) =>
    webRequest<SipPlanDetailResponse>(
      `/api/sip/plans/${encodeURIComponent(planId)}/pause`,
      {
        method: "POST",
        body: JSON.stringify(payload),
        cache: "no-store"
      }
    ),
  resumePlan: (planId: string, payload: SipStatusChangeRequest) =>
    webRequest<SipPlanDetailResponse>(
      `/api/sip/plans/${encodeURIComponent(planId)}/resume`,
      {
        method: "POST",
        body: JSON.stringify(payload),
        cache: "no-store"
      }
    ),
  stopPlan: (planId: string, payload: SipStatusChangeRequest) =>
    webRequest<SipPlanDetailResponse>(
      `/api/sip/plans/${encodeURIComponent(planId)}/stop`,
      {
        method: "POST",
        body: JSON.stringify(payload),
        cache: "no-store"
      }
    ),
  notDebited: (planId: string, effectiveDate: string) =>
    webRequest<SipBatchActionResponse>(
      `/api/sip/plans/${encodeURIComponent(planId)}/batches/${encodeURIComponent(effectiveDate)}/not-debited`,
      {
        method: "POST",
        cache: "no-store"
      }
    ),
  setTotalHolding: (fundCode: string, payload: SipTotalHoldingRequest) =>
    webRequest<SipTotalHoldingResponse>(
      `/api/sip/holdings/${encodeURIComponent(fundCode)}`,
      {
        method: "PUT",
        body: JSON.stringify(payload),
        cache: "no-store"
      }
    )
};

export type CloudSyncView = {
  version: number;
  syncedAt: string | null;
  dirty: boolean;
  funds: number;
  bytes: number;
  snapshotCount: number;
};

export type CloudAccountView = {
  userId: number;
  phoneMasked: string;
  status: number;
  sync: CloudSyncView;
  mustChangePassword: boolean;
};

export type CloudCaptchaView = {
  ticket: string;
  image: string;
};

export type CloudRestoreView = {
  board: BoardView;
  sync: CloudSyncView;
};

export type CloudSessionStateView = {
  state: "authenticated" | "anonymous" | "expired" | "disabled";
  account?: CloudAccountView;
  message?: string;
};

export type CloudWorkspaceView = {
  board: BoardView | null;
  sync: CloudSyncView;
};

export type CloudAutoSyncConflict = {
  code: string;
  message: string;
  localOnly: string[];
  cloudOnly: string[];
  changed: string[];
  cloudVersion: number;
  sipRevision: number;
  fundCode?: string;
  /** 定投冲突细分：holding_changed 可"以本机为准"转底稿，fund_removed 不可 */
  reason?: string;
};

export type CloudAutoSyncView = {
  status: "notLoggedIn" | "idle" | "upToDate" | "pulled" | "pushed" | "conflict" | "reauth" | "disabled";
  message?: string;
  userId?: number;
  syncedAt?: string | null;
  boardVersion?: number;
  sipRevision?: number;
  conflict?: CloudAutoSyncConflict;
  updated: boolean;
};

export type CloudCommandError = {
  message?: string;
  status?: number;
  code?: string;
  captchaRequired?: boolean;
  fundCode?: string;
  retryAfter?: number;
};

export const cloudApi = {
  config: () =>
    isNative
      ? tauriInvoke<AuthConfig>("cloud_auth_config")
      : Promise.resolve<AuthConfig>({ registrationMode: "open" }),
  captcha: (purpose: "login" | "register" = "login") =>
    isNative
      ? tauriInvoke<CloudCaptchaView>("cloud_captcha", { purpose })
      : Promise.reject(new Error("仅桌面版支持云端账号")),
  login: (phone: string, password: string, captchaTicket: string, captcha: string) =>
    isNative
      ? tauriInvoke<CloudAccountView>("cloud_login", {
          phone,
          password,
          captchaTicket,
          captcha
        })
      : Promise.reject(new Error("仅桌面版支持云端账号")),
  register: (payload: {
    phone: string;
    password: string;
    inviteCode: string;
    captchaTicket: string;
    captcha: string;
    consentVersion: string;
  }) =>
    isNative
      ? tauriInvoke<CloudAccountView>("cloud_register", payload)
      : Promise.reject(new Error("仅桌面版支持云端账号")),
  session: () =>
    isNative
      ? tauriInvoke<CloudAccountView | null>("cloud_session")
      : Promise.resolve(null),
  sessionState: () =>
    isNative
      ? tauriInvoke<CloudSessionStateView>("cloud_session_state")
      : Promise.resolve<CloudSessionStateView>({ state: "anonymous" }),
  logout: () =>
    isNative
      ? tauriInvoke<void>("cloud_logout")
      : Promise.resolve(),
  workspace: () =>
    isNative
      ? tauriInvoke<CloudWorkspaceView>("cloud_workspace")
      : Promise.reject(new Error("仅桌面版支持云端工作区")),
  autoSyncStatus: () =>
    isNative
      ? tauriInvoke<CloudAutoSyncView>("cloud_auto_sync_status")
      : Promise.resolve<CloudAutoSyncView>({ status: "notLoggedIn", updated: false }),
  autoSync: () =>
    isNative
      ? tauriInvoke<CloudAutoSyncView>("cloud_auto_sync")
      : Promise.resolve<CloudAutoSyncView>({ status: "notLoggedIn", updated: false }),
  resolveAutoSyncConflict: (keep: "cloud" | "local") =>
    isNative
      ? tauriInvoke<CloudAutoSyncView>("cloud_auto_sync_resolve", { keep })
      : Promise.reject(new Error("仅桌面版支持云端同步")),
  sipCapability: () =>
    isNative
      ? tauriInvoke<SipCapability>("cloud_sip_capability")
      : Promise.reject(new Error("仅桌面版支持云端定投状态")),
  sipPlans: () =>
    isNative
      ? tauriInvoke<SipPlanListResponse>("cloud_sip_plans")
      : Promise.reject(new Error("仅桌面版支持云端定投计划")),
  sipPlan: (planId: string) =>
    isNative
      ? tauriInvoke<SipPlanDetailResponse>("cloud_sip_plan", { planId })
      : Promise.reject(new Error("仅桌面版支持云端定投计划")),
  sipBatch: (planId: string, effectiveDate: string) =>
    isNative
      ? tauriInvoke<SipBatchDetailResponse>("cloud_sip_batch", { planId, effectiveDate })
      : Promise.reject(new Error("仅桌面版支持云端定投批次")),
  sipPreview: (payload: SipCreatePlanRequest) =>
    isNative
      ? tauriInvoke<SipPlanPreviewResponse>("cloud_sip_preview_plan", { payload })
      : Promise.reject(new Error("仅桌面版支持云端定投预览")),
  sipCreatePlan: (payload: SipCreatePlanRequest, idempotencyKey: string) =>
    isNative
      ? tauriInvoke<SipPlanDetailResponse>("cloud_sip_create_plan", {
          payload,
          idempotencyKey
        })
      : Promise.reject(new Error("仅桌面版支持云端定投创建")),
  sipRevisePlan: (planId: string, payload: SipRevisePlanRequest) =>
    isNative
      ? tauriInvoke<SipPlanDetailResponse>("cloud_sip_revise_plan", { planId, payload })
      : Promise.reject(new Error("仅桌面版支持云端定投修改")),
  sipPausePlan: (planId: string, payload: SipStatusChangeRequest) =>
    isNative
      ? tauriInvoke<SipPlanDetailResponse>("cloud_sip_pause_plan", { planId, payload })
      : Promise.reject(new Error("仅桌面版支持云端定投暂停")),
  sipResumePlan: (planId: string, payload: SipStatusChangeRequest) =>
    isNative
      ? tauriInvoke<SipPlanDetailResponse>("cloud_sip_resume_plan", { planId, payload })
      : Promise.reject(new Error("仅桌面版支持云端定投继续")),
  sipStopPlan: (planId: string, payload: SipStatusChangeRequest) =>
    isNative
      ? tauriInvoke<SipPlanDetailResponse>("cloud_sip_stop_plan", { planId, payload })
      : Promise.reject(new Error("仅桌面版支持云端定投停止")),
  sipNotDebited: (planId: string, effectiveDate: string) =>
    isNative
      ? tauriInvoke<SipBatchActionResponse>("cloud_sip_not_debited", {
          planId,
          effectiveDate
        })
      : Promise.reject(new Error("仅桌面版支持云端定投未扣款")),
  upload: (baseVersion: number, force = false) =>
    isNative
      ? tauriInvoke<CloudSyncView>("cloud_sync_upload", { baseVersion, force })
      : Promise.reject(new Error("仅桌面版支持云端同步")),
  restore: () =>
    isNative
      ? tauriInvoke<CloudRestoreView>("cloud_sync_restore")
      : Promise.reject(new Error("仅桌面版支持云端同步"))
};


export type CleanupReport = {
  removedTempFiles: number;
  removedCacheFiles: number;
  truncatedLogs: number;
  freedBytes: number;
};

export type FrontendLogEntry = {
  level?: string;
  source?: string;
  message: string;
  detail?: string;
};

export const api = {
  readHoldingsImportFile: async () => {
    if (isNative) return tauriInvoke<string | null>("read_holdings_import_file");
    return pickTextFile(".tsv,.txt", 8 * 1024 * 1024);
  },
  readBoardBackup: async () => {
    if (isNative) return tauriInvoke<BoardBackupPreview | null>("read_board_backup");
    const text = await pickTextFile(".json", 64 * 1024 * 1024);
    if (text == null) return null;
    return invoke<BoardBackupPreview>("preview_board_backup", { text });
  },
  exportBoardBackup: async () => {
    if (isNative) return tauriInvoke<boolean>("export_board_backup");
    const data = await invoke<{ filename: string; text: string }>("board_backup_data", {
      portable: false
    });
    downloadText(data.filename, data.text);
    return true;
  },
  exportBoardPortable: async () => {
    if (isNative) return tauriInvoke<boolean>("export_board_portable");
    const data = await invoke<{ filename: string; text: string }>("board_backup_data", {
      portable: true
    });
    downloadText(data.filename, data.text);
    return true;
  },
  restoreBoardBackup: (text: string) => invoke<BoardView>("restore_board_backup", { text }),
  openDataDirectory: () => invoke<void>("open_data_directory"),
  cleanupUselessFiles: () => invoke<CleanupReport>("cleanup_useless_files"),
  readFrontendLog: () => invoke<string>("read_frontend_log"),
  logFrontend: async (entries: FrontendLogEntry[]) => {
    if (isNative) {
      await tauriInvoke<void>("log_frontend", { entries });
      return;
    }
    // 错误日志是旁路能力：未登录或网络异常时静默放弃，不能反过来触发登出或二次报错。
    await fetch("/api/invoke", {
      method: "POST",
      credentials: "same-origin",
      keepalive: true,
      headers: {
        "Content-Type": "application/json",
        "X-Requested-With": "FundDesk",
        "X-Device-Id": getDeviceId(),
        ...getDeviceInfoHeaders()
      },
      body: JSON.stringify({ cmd: "log_frontend", args: { entries } })
    }).catch(() => undefined);
  },
  exportHoldingsBackup: async () => {
    if (isNative) return tauriInvoke<boolean>("export_holdings_backup");
    const text = await invoke<string>("holdings_backup_text");
    downloadText("基金看板-持仓备份.tsv", text, "text/tab-separated-values");
    return true;
  },
  copyHoldingsImportTemplate: () => copyText(holdingsImportTemplate),
  importHoldings: (rows: HoldingsImportRow[], overwrite: boolean) =>
    invoke<HoldingsImportResult>("import_holdings", { rows, overwrite }),
  bootstrap: () => invoke<Bootstrap>("bootstrap"),
  boardRefreshRemaining: () => invoke<number | null>("board_refresh_remaining"),
  refreshBoard: () => invoke<BoardView>("refresh_board"),
  indices: (refresh = true) =>
    isNative
      ? tauriInvoke<void>("indices", { refresh })
      : invoke<IndexRefresh>("indices", { refresh }),
  asianIndices: () => invoke<IndexQuote[]>("asian_indices"),
  redIndexValuation: (force = false) =>
    invoke<RedIndexBoard>("red_index_valuation", { force }),
  indexTrend: (index: string) => invoke<IndexTrend>("index_trend", { index }),
  indexHistory: (index: string, months: number, force: boolean) =>
    invoke<Nav[]>("index_history", { index, months, force }),
  indexBars: (index: string, months: number, force: boolean) =>
    invoke<IndexHistorySeries>("index_bars", { index, months, force }),
  searchFunds: (keyword: string) => invoke<{ code: string; name: string; kind: string }[]>("search_funds", { keyword }),
  addFund: (code: string, group: string | null = null) =>
    invoke<BoardView>("add_fund", { code, group }),
  removeFund: (code: string) => invoke<BoardView>("remove_fund", { code }),
  setHolding: (code: string, shares: number | null, cost: number | null) =>
    invoke<BoardView>("set_holding", { code, shares, cost }),
  saveSettings: (theme: string, interval: number) => invoke<BoardView>("save_settings", { theme, interval }),
  saveMenuBar: (visible: boolean, items: MenuBarItem[]) =>
    invoke<BoardView>("save_menu_bar", { visible, items }),
  saveMobileImage: async (filename: string, data: string) => {
    if (isNative) return tauriInvoke<boolean>("save_mobile_image", { filename, data });
    downloadBase64(filename, data);
    return true;
  },
  saveVisibleColumns: (columns: string[]) => invoke<BoardView>("save_visible_columns", { columns }),
  reorderColumns: (columns: string[]) => invoke<BoardView>("reorder_columns", { columns }),
  moveFund: (code: string, target: string, after: boolean, visible: string[]) =>
    invoke<BoardView>("move_fund", { code, target, after, visible }),
  setGroups: (code: string, groups: string[]) => invoke<BoardView>("set_groups", { code, groups }),
  moveDetailTab: (source: string, target: string) =>
    invoke<BoardView>("move_detail_tab", { source, target }),
  fundTemperature: (code: string, force = false) =>
    invoke<TemperatureCard>("fund_temperature", { code, force }),
  chooseTemperatureFolder: () => invoke<string | null>("choose_temperature_folder"),
  createTemperatureExportFolder: (parent: string) =>
    invoke<string>("create_temperature_export_folder", { parent }),
  writeTemperatureAssets: (folder: string, assets: TemperatureAssets) =>
    invoke<string[]>("write_temperature_assets", { folder, assets }),
  writeTemperatureVideo: (folder: string, cards: TemperatureVideoCard[], secondsPerScene: number) =>
    invoke<string>("write_temperature_video", { folder, cards, secondsPerScene }),
  openTemperatureFolder: (folder: string) =>
    invoke<void>("open_temperature_folder", { folder }),
  chooseRedIndexPosterFolder: () => invoke<string | null>("choose_red_index_poster_folder"),
  writeRedIndexPosters: (folder: string, assets: RedIndexPosterAssets[]) =>
    invoke<RedIndexPosterBatch>("write_red_index_posters", { folder, assets }),
  writePublishManifest: (folder: string, manifest: string) =>
    invoke<string>("write_publish_manifest", { folder, manifest }),
  fundDetail: (code: string, force = false) => invoke<FundDetail>("fund_detail", { code, force }),
  fundFeeRate: (code: string) => invoke<FundFeeRate>("fund_fee_rate", { code }),
  fundThemeNews: (code: string, force = false) =>
    invoke<ThemeNews>("fund_theme_news", { code, force }),
  stockHistory: (symbol: string, range: StockHistoryRange) =>
    invoke<StockHistory>("stock_history", { symbol, range }),
  fundDisclosure: (code: string) => invoke<FundDisclosure>("fund_disclosure", { code }),
  marketCenter: (category: string, period: string) =>
    invoke<MarketCenter>("market_center", { category, period }),
  nationalTeam: (force = false) => invoke<NationalTeam>("national_team", { force }),
  futuresQuotes: () => invoke<FuturesQuote[]>("futures_quotes"),
  searchFutures: (keyword: string) => invoke<FuturesSuggestion[]>("search_futures", { keyword }),
  addFutures: (symbol: string, title: string) =>
    invoke<FuturesQuote[]>("add_futures", { symbol, title }),
  removeFutures: (symbol: string) => invoke<FuturesQuote[]>("remove_futures", { symbol }),
  reorderFutures: (order: string[]) => invoke<void>("reorder_futures", { order }),
  futuresIntraday: (symbol: string) => invoke<FuturesIntraday>("futures_intraday", { symbol }),
  futuresDetail: (symbol: string) => invoke<FuturesDetail>("futures_detail", { symbol })
};

export const SWIFT_EPOCH = 978_307_200;

export const COLUMN_TITLES: Record<string, string> = {
  name: "基金名称",
  estimateRate: "估算涨跌",
  dayProfit: "日收益",
  value: "持有金额",
  profit: "持有收益",
  profitRate: "持有收益率",
  estimateTime: "估算时间",
  code: "代码",
  nav: "净值 / 万份",
  navDate: "净值日",
  navRate: "净值涨跌",
  estimate: "估算净值"
};

export const DETAIL_TITLES: Record<string, string> = {
  estimate: "盘中估算",
  history: "历史净值",
  returns: "累计收益",
  holdings: "持仓明细",
  profile: "基金概况",
  observation: "观察数据",
  managers: "基金经理",
  news: "主题新闻"
};

export const FUTURES_TITLES: Record<string, string> = {
  VX: "VIX 恐慌指数期货",
  CL: "纽约原油",
  OIL: "布伦特原油",
  GC: "纽约黄金",
  XAU: "伦敦金（现货黄金）",
  SI: "纽约白银",
  HG: "美铜",
  CAD: "伦铜",
  CHA50CFD: "富时中国 A50 期货",
  ES: "标普 500 指数期货",
  YM: "道琼斯指数期货"
};

export const INDEX_TITLES: Record<string, string> = {
  sh000001: "上证指数",
  sh000300: "沪深300",
  sz399001: "深证成指",
  sz399006: "创业板指",
  hkHSI: "恒生指数",
  usINX: "标普500",
  usIXIC: "纳斯达克综合",
  jpN225: "日经225",
  krKS11: "韩国综合指数"
};

export function indexTitle(code: string): string {
  return INDEX_TITLES[code] ?? code;
}

export function futuresTitle(instrument: string): string {
  return FUTURES_TITLES[instrument] ?? instrument;
}

export function futuresKind(instrument: string): string {
  return instrument === "XAU" ? "现货报价（CFD）" : "CFD";
}

export function swiftDate(value: number): Date {
  return new Date((value + SWIFT_EPOCH) * 1000);
}

export function formatSwiftTime(value: number, timeZone = "Asia/Shanghai"): string {
  return swiftDate(value).toLocaleTimeString("zh-CN", {
    timeZone,
    hour: "2-digit",
    minute: "2-digit",
    hour12: false
  });
}

const chinaDateTimeFormatter = new Intl.DateTimeFormat("sv-SE", {
  timeZone: "Asia/Shanghai",
  year: "numeric",
  month: "2-digit",
  day: "2-digit",
  hour: "2-digit",
  minute: "2-digit",
  hour12: false
});

const chinaClockFormatter = new Intl.DateTimeFormat("sv-SE", {
  timeZone: "Asia/Shanghai",
  hour: "2-digit",
  minute: "2-digit",
  hour12: false
});

const chinaDayFormatter = new Intl.DateTimeFormat("sv-SE", {
  timeZone: "Asia/Shanghai",
  year: "numeric",
  month: "2-digit",
  day: "2-digit"
});

export function formatChinaDateTime(value: number): string {
  const date = new Date((value + SWIFT_EPOCH) * 1000);
  const parts = chinaDateTimeFormatter.formatToParts(date);
  const part = (type: Intl.DateTimeFormatPartTypes) => parts.find((item) => item.type === type)?.value ?? "";
  return `${part("year")}-${part("month")}-${part("day")} ${part("hour")}:${part("minute")}`;
}

export function formatChinaTime(value: number): string {
  return chinaClockFormatter.format(new Date((value + SWIFT_EPOCH) * 1000));
}

export function chinaTodayText(): string {
  return chinaDayFormatter.format(new Date());
}

/** 数据时间：统一显示为 MM-DD HH:mm，完整日期保留在 title 中。 */
export function formatDataTime(value: number): string {
  return formatChinaDateTime(value).slice(5);
}

/** 数据时间：用于后端已格式化的 YYYY-MM-DD HH:mm:ss 字符串。 */
export function formatDataStamp(value: string): string {
  const normalized = value.trim().replace("T", " ");
  return normalized.length >= 16 ? normalized.slice(5, 16) : normalized;
}

/** 获取时间：当天显示 HH:mm，跨天显示 MM-DD HH:mm。 */
export function formatFetchTime(value: number = Date.now()): string {
  const text = chinaDateTimeFormatter.format(new Date(value));
  return text.startsWith(chinaTodayText()) ? text.slice(11, 16) : text.slice(5, 16);
}

/** 获取时间：用于后端已格式化的 YYYY-MM-DD HH:mm:ss 字符串。 */
export function formatFetchStamp(value: string): string {
  const normalized = value.trim().replace("T", " ");
  const [date, time] = normalized.split(" ");
  if (!date || !time) return value;
  return date === chinaTodayText() ? time.slice(0, 5) : `${date.slice(5)} ${time.slice(0, 5)}`;
}

export function formatError(reason: unknown): string {
  const text = String(reason ?? "").trim();
  if (!text || text === "[object Object]") return "操作失败，请稍后重试。";
  const friendly = text
    .replace(/^Error:\s*/i, "")
    .replace(/error sending request for url \([^)]*\)/gi, "网络暂不可用，请稍后重试")
    .replace(/error sending request for url:?/gi, "网络暂不可用，请稍后重试")
    .replace(/https?:\/\/\S+/g, "数据源")
    .replace(/request failed with status code (\d+)/gi, "数据源请求失败（$1）")
    .replace(/\b(failed to fetch|load failed)\b/gi, "网络暂不可用")
    .replace(/\btime(?:d)?\s*out\b|\btimeout\b/gi, "请求超时")
    .trim();
  return friendly || "操作失败，请稍后重试。";
}

export function formatMoney(value?: number, digits = 2): string {
  if (value === undefined || value === null || !Number.isFinite(value)) return "—";
  const text = value.toFixed(digits);
  const [integer, fraction] = text.split(".");
  const grouped = integer.replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  return fraction === undefined ? grouped : `${grouped}.${fraction}`;
}

/** 编辑框里的十进制文本：按指定最多小数位展示，去掉 f64 尾差（8111.360000000001 → 8111.36）。 */
export function formatInputDecimal(value?: number | null, digits = 8): string {
  if (value === undefined || value === null || !Number.isFinite(value)) return "";
  const fixed = value.toFixed(digits).replace(/(\.\d*?[1-9])0+$/, "$1").replace(/\.0+$/, "");
  return fixed === "-0" ? "0" : fixed;
}

export function formatSigned(value?: number, digits = 2): string {
  if (value === undefined || value === null || !Number.isFinite(value)) return "—";
  if (value === 0) return formatMoney(0, digits);
  return `${value > 0 ? "+" : "−"}${formatMoney(Math.abs(value), digits)}`;
}

export function formatPercent(value?: number, digits = 2): string {
  if (value === undefined || value === null || !Number.isFinite(value)) return "—";
  if (value === 0) return `${(0).toFixed(digits)}%`;
  return `${value > 0 ? "+" : "−"}${Math.abs(value).toFixed(digits)}%`;
}
