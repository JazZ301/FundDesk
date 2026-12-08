import { invoke } from "@tauri-apps/api/core";
import type { HoldingsImportRow } from "./holdingsImport";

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
  driftCagr?: number | null;
  driftExcess?: number | null;
  driftDays?: number | null;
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

export type MenuBarItem = "points" | "rate" | "dayProfit";

export type BoardView = {
  rows: FundRow[];
  summary: Summary;
  counts: { all: number; holding: number; macd: number; red: number };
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
  change: number;
  rate: number;
  timestamp: string;
  turnover?: number;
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

type HoldingsImportResult = {
  board: BoardView;
  report: { added: number; updated: number; unchanged: number };
};


export type TCashEntry = {
  id: string;
  date: string;
  kind: string;
  amount: number;
  note: string;
};

export type TPlan = {
  fundCode: string;
  enabled: boolean;
  baseShares: number;
  baseCost: number;
  baseNav: number;
  cashInitial: number;
  cashEntries: TCashEntry[];
  rangeLow?: number | null;
  rangeHigh?: number | null;
  rangeSource: string;
  gridCount: number;
  unitRatio: number;
  maxPositionRatio: number;
  minSpread: number;
  freeSellableRatio: number;
  updatedAt: string;
};

export type TTrade = {
  id: string;
  fundCode: string;
  direction: "buy" | "sell";
  intent: "t_leg" | "add_on";
  tradeDate: string;
  navDate: string;
  shares: number;
  amount: number;
  nav?: number | null;
  fee: number;
  pairId: string;
  legRole: string;
  status: string;
  note: string;
  createdAt: string;
};

export type TView = {
  plan: TPlan | null;
  holding: { shares: number; cost: number; value: number; profit: number; profitRate: number; payback: number };
  range: {
    low: number; high: number; amplitude: number; slopePct: number; position: number;
    touchesLow: number; touchesHigh: number; days: number; valid: boolean; source: string;
  } | null;
  score: {
    total: number; b1: number; b2: number; b3: number; b4: number;
    atr: number; coverage: number;
    verdict: string; veto: string[]; reasons: string[];
  };
  grid: { levels: number[]; sell: number[]; buy: number[]; width: number } | null;
  levels: {
    index: number; side: "buy" | "sell"; nav: number; shares: number; amount: number;
    targetNav: number; targetAmount: number; profit: number; distance: number; active: boolean;
  }[];
  advice: {
    action: string; title: string; sub: string; triggerNav: number; shares: number;
    amount: number; fee: number; targetNav: number; targetAmount: number; expectedProfit: number;
    reasons: string[]; basis: string[]; conditions: string[]; risk: string; date: string;
  };
  trades: TTrade[];
  stats: {
    rounds: number; net: number; fees: number; cost: number; costBefore: number;
    payback: number; paybackBefore: number; openLegs: number;
    lossAmount: number; avgRoundProfit: number;
  };
  cash: { initial: number; balance: number; used: number };
  history: { day: string; value: number }[];
  nav: number;
  navDay: string;
  averaging: AveragingRow[];
  drift: DriftView | null;
};

export type AveragingRow = {
  amount: number;
  newShares: number;
  totalShares: number;
  cost: number;
  payback: number;
  paybackDrop: number;
};

export type DriftView = {
  days: number;
  years: number;
  cagr: number;
  cash: number;
  excess: number;
  beatCash: boolean;
};

export const api = {
  readHoldingsImportFile: () => invoke<string | null>("read_holdings_import_file"),
  readBoardBackup: () => invoke<BoardBackupPreview | null>("read_board_backup"),
  exportBoardBackup: () => invoke<boolean>("export_board_backup"),
  restoreBoardBackup: (text: string) => invoke<BoardView>("restore_board_backup", { text }),
  openDataDirectory: () => invoke<void>("open_data_directory"),
  exportHoldingsBackup: () => invoke<boolean>("export_holdings_backup"),
  saveHoldingsImportTemplate: () => invoke<boolean>("save_holdings_import_template"),
  importHoldings: (rows: HoldingsImportRow[], overwrite: boolean) =>
    invoke<HoldingsImportResult>("import_holdings", { rows, overwrite }),
  bootstrap: () => invoke<Bootstrap>("bootstrap"),
  boardRefreshRemaining: () => invoke<number | null>("board_refresh_remaining"),
  refreshBoard: () => invoke<void>("refresh_board"),
  indices: (refresh = true) => invoke<void>("indices", { refresh }),
  asianIndices: () => invoke<IndexQuote[]>("asian_indices"),
  redIndexValuation: (force = false) =>
    invoke<RedIndexBoard>("red_index_valuation", { force }),
  indexTrend: (index: string) => invoke<IndexTrend>("index_trend", { index }),
  indexHistory: (index: string, months: number, force: boolean) =>
    invoke<Nav[]>("index_history", { index, months, force }),
  searchFunds: (keyword: string) => invoke<{ code: string; name: string; kind: string }[]>("search_funds", { keyword }),
  addFund: (code: string, group: string | null = null) =>
    invoke<BoardView>("add_fund", { code, group }),
  removeFund: (code: string) => invoke<BoardView>("remove_fund", { code }),
  setHolding: (code: string, shares: number | null, cost: number | null) =>
    invoke<BoardView>("set_holding", { code, shares, cost }),
  tView: (code: string) => invoke<TView>("t_view", { code }),
  tAveraging: (code: string, amount: number) => invoke<AveragingRow>("t_averaging", { code, amount }),
  tSavePlan: (code: string, plan: TPlan) => invoke<TView>("t_save_plan", { code, plan }),
  tAddTrade: (trade: TTrade) => invoke<TView>("t_add_trade", { trade }),
  tDeleteTrade: (id: string) => invoke<TView>("t_delete_trade", { id }),
  saveSettings: (theme: string, interval: number) => invoke<BoardView>("save_settings", { theme, interval }),
  saveMenuBar: (visible: boolean, items: MenuBarItem[]) =>
    invoke<BoardView>("save_menu_bar", { visible, items }),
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
  fundDetail: (code: string, force = false) => invoke<FundDetail>("fund_detail", { code, force }),
  fundThemeNews: (code: string, force = false) =>
    invoke<ThemeNews>("fund_theme_news", { code, force }),
  stockHistory: (symbol: string, range: StockHistoryRange) =>
    invoke<StockHistory>("stock_history", { symbol, range }),
  fundDisclosure: (code: string) => invoke<FundDisclosure>("fund_disclosure", { code }),
  marketCenter: (category: string, period: string) =>
    invoke<MarketCenter>("market_center", { category, period }),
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
  news: "主题新闻",
  "t-assistant": "成本管理"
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

export const FUTURES_ORDER = [
  "VX",
  "CL",
  "OIL",
  "GC",
  "XAU",
  "SI",
  "HG",
  "CAD",
  "CHA50CFD",
  "ES",
  "YM"
];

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

export function formatChinaDateTime(value: number): string {
  const date = new Date((value + SWIFT_EPOCH) * 1000);
  const parts = new Intl.DateTimeFormat("sv-SE", {
    timeZone: "Asia/Shanghai",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false
  }).formatToParts(date);
  const part = (type: Intl.DateTimeFormatPartTypes) => parts.find((item) => item.type === type)?.value ?? "";
  return `${part("year")}-${part("month")}-${part("day")} ${part("hour")}:${part("minute")}`;
}

export function formatChinaTime(value: number): string {
  return new Intl.DateTimeFormat("sv-SE", {
    timeZone: "Asia/Shanghai",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false
  }).format(new Date((value + SWIFT_EPOCH) * 1000));
}

export function chinaTodayText(): string {
  return new Intl.DateTimeFormat("sv-SE", {
    timeZone: "Asia/Shanghai",
    year: "numeric",
    month: "2-digit",
    day: "2-digit"
  }).format(new Date());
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
  const text = new Intl.DateTimeFormat("sv-SE", {
    timeZone: "Asia/Shanghai",
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    hour12: false
  }).format(new Date(value));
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
  return value.toLocaleString("zh-CN", { minimumFractionDigits: digits, maximumFractionDigits: digits });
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
