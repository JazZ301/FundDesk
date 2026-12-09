(() => {
  "use strict";

  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
  const money = (value, digits = 2) => value == null || !Number.isFinite(value)
    ? "—"
    : value.toLocaleString("zh-CN", { minimumFractionDigits: digits, maximumFractionDigits: digits });
  const signed = (value, digits = 2) => value == null || !Number.isFinite(value)
    ? "—"
    : `${value >= 0 ? "+" : "−"}${money(Math.abs(value), digits)}`;
  const percent = (value, digits = 2) => value == null || !Number.isFinite(value)
    ? "—"
    : `${value >= 0 ? "+" : "−"}${Math.abs(value).toFixed(digits)}%`;
  const icon = (name, className = "") => `<svg${className ? ` class="${className}"` : ""} aria-hidden="true"><use href="#i-${name}"/></svg>`;
  const tone = (value) => value == null || value === 0 ? "flat" : value > 0 ? "up" : "down";

  const FUNDS = [
    {
      code: "110020", name: "易方达沪深300ETF联接A", kind: "指数型-股票", groups: [],
      shares: 20000, cost: 1.5, value: 33698, profit: 3698, profitRate: 12.33,
      nav: 1.6849, navDay: "11-27", navRate: 4.01, estimateValue: 1.7012,
      estimateRate: 4.01, estimateTime: "16:05", dayProfit: 1299.16,
      dayProfitDay: "11-27", estimateSource: "目标 ETF", hasObservation: false,
      spark: [72, 70, 72, 67, 69, 63, 66, 58, 61, 54, 56, 48, 46, 42, 45, 38]
    },
    {
      code: "161725", name: "招商中证白酒指数(LOF)A", kind: "指数型-股票", groups: [],
      shares: 30000, cost: 0.6, value: 17121, profit: -879, profitRate: -4.88,
      nav: 0.5707, navDay: "11-27", navRate: 0.9, estimateValue: 0.5758,
      estimateRate: 0.9, estimateTime: "15:55", dayProfit: 152.71,
      dayProfitDay: "11-27", estimateSource: "新浪财经", hasObservation: false,
      spark: [60, 58, 64, 61, 63, 68, 66, 71, 69, 74, 72, 78, 75, 79, 76, 73]
    },
    {
      code: "270042", name: "广发纳斯达克100ETF联接人民币(QDII)A", kind: "QDII-指数", groups: [],
      shares: 3000, cost: 6.5, value: 21321.6, profit: 1821.6, profitRate: 9.34,
      nav: 7.1072, navDay: "11-26", navRate: 2.22, estimateValue: 7.1094,
      estimateRate: 0.03, estimateTime: "05:00", dayProfit: 6.39,
      dayProfitDay: "11-26", estimateSource: "新浪财经", hasObservation: false,
      spark: [45, 46, 44, 49, 47, 52, 50, 55, 53, 57, 56, 61, 58, 62, 60, 64]
    },
    {
      code: "000216", name: "华安黄金ETF联接A", kind: "商品型", groups: [],
      shares: 8000, cost: 2.4, value: 21649.6, profit: 2449.6, profitRate: 12.76,
      nav: 2.7062, navDay: "11-27", navRate: 2.32, estimateValue: 2.7690,
      estimateRate: 2.32, estimateTime: "15:59", dayProfit: 490.87,
      dayProfitDay: "11-27", estimateSource: "新浪财经", hasObservation: false,
      spark: [78, 75, 73, 76, 70, 71, 64, 66, 58, 62, 53, 55, 47, 50, 43, 40]
    },
    {
      code: "090010", name: "大成中证红利指数A", kind: "指数型-股票", groups: ["red"],
      shares: 10000, cost: 2.8, value: 27021, profit: -979, profitRate: -3.5,
      nav: 2.7021, navDay: "11-27", navRate: 0.07, estimateValue: 2.7176,
      estimateRate: 0.07, estimateTime: "15:52", dayProfit: 18.9,
      dayProfitDay: "11-27", estimateSource: "新浪财经", hasObservation: true,
      macdScore: 48.2, macdGrade: "有条件适配", macdRecommendation: "观察区",
      redTotal: -3, redLevel: "观察区", redAdvice: "估值偏高，保持观察，暂缓加仓。",
      spark: [59, 57, 61, 60, 63, 62, 65, 64, 67, 66, 69, 67, 71, 68, 70, 69]
    },
    {
      code: "007300", name: "国联安中证半导体ETF联接A", kind: "指数型-股票", groups: ["macd"],
      shares: 6000, cost: 2.5, value: 19028.4, profit: 4028.4, profitRate: 26.86,
      nav: 3.1714, navDay: "11-27", navRate: 14.42, estimateValue: 3.0504,
      estimateRate: 14.42, estimateTime: "16:04", dayProfit: 2397.99,
      dayProfitDay: "11-27", estimateSource: "新浪财经", hasObservation: true, theme: "半导体",
      macdScore: 88.7, macdGrade: "优先适配", macdRecommendation: "优先适配",
      spark: [36, 41, 38, 49, 44, 56, 51, 63, 59, 72, 66, 81, 76, 88, 83, 91]
    },
    {
      code: "005827", name: "易方达蓝筹精选混合", kind: "混合型", groups: [],
      shares: 15000, cost: 1.4, value: 20566.5, profit: -433.5, profitRate: -2.06,
      nav: 1.3711, navDay: "11-27", navRate: 2.62, estimateValue: 1.4045,
      estimateRate: 2.62, estimateTime: "15:28", dayProfit: 525.09,
      dayProfitDay: "11-27", estimateSource: "新浪财经", hasObservation: false,
      spark: [64, 62, 66, 63, 68, 65, 72, 69, 74, 70, 77, 73, 80, 76, 82, 79]
    },
    {
      code: "163406", name: "兴全合润混合A", kind: "混合型", groups: [],
      shares: 10000, cost: 1.6, value: 19402, profit: 3402, profitRate: 21.26,
      nav: 1.9402, navDay: "11-27", navRate: 9.01, estimateValue: 1.8159,
      estimateRate: 9.01, estimateTime: "15:36", dayProfit: 1603.6,
      dayProfitDay: "11-27", estimateSource: "新浪财经", hasObservation: false,
      spark: [42, 44, 40, 48, 45, 53, 49, 58, 54, 63, 58, 69, 65, 74, 70, 78]
    }
  ];

  const INDICES = [
    { code: "sh000001", name: "上证指数", value: "3,606.49", rate: "+3.73%", change: "+129.61", stamp: "11-27 16:14" },
    { code: "sh000300", name: "沪深300", value: "4,063.06", rate: "+4.17%", change: "+162.51", stamp: "11-27 16:14" },
    { code: "sz399001", name: "深证成指", value: "10,814.02", rate: "+2.11%", change: "+729.98", stamp: "11-27 16:14" },
    { code: "sz399006", name: "创业板指", value: "2,443.96", rate: "+2.11%", change: "+254.14", stamp: "11-27 16:14" },
    { code: "hkHSI", name: "恒生指数", value: "22,694.77", rate: "+2.11%", change: "+467.89", stamp: "11-27 18:30" },
    { code: "usSPX", name: "标普500", value: "7,297.49", rate: "+1.60%", change: "+114.71", stamp: "11-27 13:38" },
    { code: "usIXIC", name: "纳斯达克", value: "24,129.50", rate: "+2.31%", change: "+543.70", stamp: "11-27 14:15" },
    { code: "jpN225", name: "日经225", value: "38,142.20", rate: "−0.64%", change: "−245.22", stamp: "11-27 14:00" },
    { code: "krKS11", name: "韩国KOSPI", value: "2,455.30", rate: "+0.86%", change: "+20.91", stamp: "11-27 14:20" }
  ];

  const RED_INDICES = [
    { pos: 1, name: "红利低波", code: "H30269", temperature: 54.1, pe: 8.75, pe10: "99.3%", pb: 0.93, yield: "4.50%", spread: "9.86pp", rsi: "54", ret52: "−2.54%", tone: "warm" },
    { pos: 2, name: "中证红利", code: "000922", temperature: 57.8, pe: 8.32, pe10: "96.3%", pb: 1.01, yield: "4.36%", spread: "9.62pp", rsi: "58", ret52: "1.12%", tone: "warm" },
    { pos: 3, name: "红利低波100", code: "930955", temperature: 69.9, pe: 9.06, pe10: "79.3%", pb: null, yield: "4.12%", spread: "8.94pp", rsi: "61", ret52: "4.62%", tone: "neutral" },
    { pos: 4, name: "东证红利低波", code: "931446", temperature: 75.5, pe: 9.28, pe10: "68.9%", pb: null, yield: "3.98%", spread: "8.76pp", rsi: "64", ret52: "6.80%", tone: "neutral" }
  ];

  const FUTURES = [
    { symbol: "VX", name: "VIX 恐慌指数期货", meta: "VX · CFD", price: "22.93", rate: "−8.37%", time: "02:14", dir: "down", points: [50, 48, 47, 45, 42, 44, 38, 40, 36, 32, 35, 28] },
    { symbol: "CL", name: "纽约原油", meta: "CL · CFD", price: "83.25", rate: "−0.52%", time: "03:44", dir: "down", points: [35, 36, 34, 37, 35, 39, 36, 38, 34, 33, 31, 30] },
    { symbol: "OIL", name: "布伦特原油", meta: "OIL · CFD", price: "90.70", rate: "−1.06%", time: "03:59", dir: "down", points: [41, 42, 39, 40, 38, 39, 36, 37, 34, 33, 32, 31] },
    { symbol: "GC", name: "纽约黄金", meta: "GC · CFD", price: "3,684.27", rate: "+3.36%", time: "03:44", dir: "up", points: [33, 35, 34, 39, 41, 39, 46, 48, 51, 55, 53, 58] },
    { symbol: "XAU", name: "伦敦金（现货黄金）", meta: "XAU · 现货报价", price: "3,654.15", rate: "+2.46%", time: "03:43", dir: "up", points: [36, 37, 35, 39, 40, 44, 43, 47, 50, 49, 54, 56] },
    { symbol: "SI", name: "纽约白银", meta: "SI · CFD", price: "44.06", rate: "+8.70%", time: "03:44", dir: "up", points: [27, 31, 28, 38, 33, 47, 42, 54, 49, 62, 58, 70] },
    { symbol: "HG", name: "美铜", meta: "HG · CFD", price: "562.69", rate: "+3.79%", time: "03:44", dir: "up", points: [34, 36, 35, 40, 38, 44, 42, 47, 46, 51, 49, 55] },
    { symbol: "CHA50CFD", name: "富时中国 A50 期货", meta: "CHA50CFD · CFD", price: "13,052.90", rate: "−0.08%", time: "05:14", dir: "down", points: [44, 43, 46, 45, 43, 47, 46, 44, 43, 45, 42, 43] },
    { symbol: "ES", name: "标普500指数期货", meta: "ES · CFD", price: "7,313.10", rate: "+1.63%", time: "02:14", dir: "up", points: [35, 38, 37, 41, 44, 42, 48, 46, 50, 52, 51, 55] }
  ];

  const SECTORS = [
    { name: "半导体", amount: "+6.42%", range: 92 },
    { name: "证券", amount: "+5.10%", range: 77 },
    { name: "白酒", amount: "+3.87%", range: 62 },
    { name: "军工", amount: "+3.62%", range: 57 },
    { name: "新能源", amount: "+2.94%", range: 48 },
    { name: "医药", amount: "+2.26%", range: 39 },
    { name: "银行", amount: "−0.42%", range: 29, down: true },
    { name: "煤炭", amount: "−0.86%", range: 22, down: true }
  ];

  const SCREEN_GROUPS = [
    {
      label: "核心页面",
      items: [
        ["board-all", "看板 · 全部自选"],
        ["board-holdings", "看板 · 我的持仓"],
        ["board-macd", "看板 · MACD 观察"],
        ["board-red", "看板 · 红利观察"],
        ["board-table", "看板 · 表格视图"],
        ["detail-holdings", "详情 · 持仓明细"],
        ["detail-estimate", "详情 · 盘中估算"],
        ["detail-history", "详情 · 历史净值"],
        ["detail-returns", "详情 · 累计收益"],
        ["detail-profile", "详情 · 基金概况"],
        ["detail-observation", "详情 · MACD 观察"],
        ["detail-red", "详情 · 红利估值"],
        ["detail-news", "详情 · 主题新闻"],
        ["market", "行情中心"],
        ["market-index", "指数详情"],
        ["futures", "期货列表"],
        ["futures-detail", "期货详情"],
        ["me", "我的"]
      ]
    },
    {
      label: "流程与弹层",
      items: [
        ["add-fund", "添加基金"],
        ["holding-edit", "编辑持仓"],
        ["board-actions", "长按操作单"],
        ["board-options", "列与排序"],
        ["import-holdings", "持仓导入"],
        ["import-preview", "导入预览"],
        ["data-backup", "数据与备份"],
        ["backup-preview", "恢复备份预览"],
        ["red-index", "红利指数"],
        ["temperature", "温度卡导出"],
        ["widget", "桌面小组件"],
        ["usage-guide", "使用向导"],
        ["settings", "外观与刷新"],
        ["update", "关于与更新"],
        ["disclaimer", "免责声明"],
        ["community", "社群"],
        ["support", "支持开发"],
        ["stock-detail", "股票走势"]
      ]
    },
    {
      label: "状态样例",
      items: [
        ["empty", "空看板"],
        ["offline", "弱网与过期数据"]
      ]
    }
  ];

  const SCREEN_META = {
    "board-all": {
      title: "看板 · 全部自选",
      summary: "首屏回答“我有多少钱、今天怎么样”，同时保留 PC 的筛选、排序、列设置、金额隐藏和长按操作。",
      features: ["总资产、最近披露日收益、持有收益、总成本、收益率", "指数横条、基金卡片、迷你走势、刷新倒计时", "全部 / 持仓 / MACD / 红利四组筛选", "下拉刷新、金额隐藏、添加基金"],
      decision: "PC 的五张汇总卡收成“主资产卡 + 三格指标”；底栏只保留四个一级入口，观察组作为看板筛选。"
    },
    "board-holdings": {
      title: "看板 · 我的持仓",
      summary: "在全部自选的基础上按持有份额过滤，汇总仍展示全部持仓，避免切换页面后失去全局口径。",
      features: ["持有基金卡片、持有金额、收益、日收益", "与看板相同的搜索、排序、金额隐藏", "空持仓引导"],
      decision: "保留 PC 的“我的持仓”语义，但不再占用底部 Tab；用顶部筛选保持一屏可达。"
    },
    "board-macd": {
      title: "看板 · MACD 观察",
      summary: "分组概览 + 单基金适配度，完整保留 PC 的组内持有金额、收益和各适配档位分布。",
      features: ["组内持有金额与持有收益", "优先适配 / 适配 / 有条件适配 / 不推荐分布", "MACD 评分、评级和推荐", "进入详情看完整净值与 MACD 图"],
      decision: "组概览和基金列表同屏，适合手机上“先看分布、再看单只”的阅读顺序。"
    },
    "board-red": {
      title: "看板 · 红利观察",
      summary: "保留红利基金的估值摘要，同时把红利指数作为同一页的二级切换，避免 PC 长页面在手机上过深。",
      features: ["组内持有金额、收益与加仓/定投/持有/观察/减仓分布", "红利基金卡片与估值评分", "切换基金 / 红利指数", "温度卡与海报入口"],
      decision: "PC 的红利基金列表与四指数面板改为“基金 / 红利指数”两段；两段都保留，不删功能。"
    },
    "board-table": {
      title: "看板 · 表格视图",
      summary: "默认卡片，一键切到完整表格。PC 的每个字段、列显示、列顺序和排序仍然可见。",
      features: ["基金名称冻结列 + 横向滚动全部字段", "显示列 / 排序 / 编辑顺序", "持仓库、估算、净值、净值日、估算时间", "保留长按操作"],
      decision: "手机不压缩成不可读的多列表格；首列冻结，其余列横向浏览，保留 PC 的字段和操作习惯。"
    },
    "detail-holdings": {
      title: "详情 · 持仓明细",
      summary: "基金详情的默认入口，报价、本地持仓、公开披露持仓和股票行情分层呈现。",
      features: ["最新净值与盘中估算双卡", "本地持仓编辑、收益说明", "公开披露持仓、目标 ETF 展开", "持仓股票走势入口"],
      decision: "PC 的宽表变为分组列表，股票名称仍可点开走势；目标 ETF 入口保留为可展开卡片。"
    },
    "detail-estimate": {
      title: "详情 · 盘中估算",
      summary: "把盘中估算作为独立标签，支持目标 ETF 来源、休市/过期状态和触摸查看。",
      features: ["估算净值、估算涨跌、估值时间", "分时图和刷新", "目标 ETF / 新浪财经来源标注", "QDII 的简单折线兜底"],
      decision: "图表自适应屏宽，横轴标签减少但不丢时间点；触摸十字线替代桌面悬浮提示。"
    },
    "detail-history": {
      title: "详情 · 历史净值",
      summary: "完整保留近 1 月到成立以来的区间、单位净值/累计净值和最近披露表。",
      features: ["7 个区间、单位/累计净值切换", "净值曲线和最近 8 个披露日", "刷新、数据时间和 degraded 提示", "返回保持看板位置"],
      decision: "区间和样式改为横向可滚动控件，图表下方保留最近披露表。"
    },
    "detail-returns": {
      title: "详情 · 累计收益",
      summary: "按披露日涨跌复利计算，保留零基准、区间切换和数据来源说明。",
      features: ["7 个区间", "累计收益曲线、零基准", "货币基金的万份收益口径", "刷新与数据时间"],
      decision: "图表触摸读数，区间控件与历史净值保持一致。"
    },
    "detail-profile": {
      title: "详情 · 基金概况",
      summary: "基金档案、阶段涨幅、经理档案与历任区间全部保留。",
      features: ["类型、公司、经理、规模、申赎状态", "累计净值、费率、阶段收益排名", "经理简介与历任区间", "刷新与口径说明"],
      decision: "双列档案卡在窄屏改单列；经理简介用展开项，避免首屏过长。"
    },
    "detail-observation": {
      title: "详情 · MACD 观察",
      summary: "完整保留 MACD 适配度、五段评分、指标矩阵、净值与 MACD 双图。",
      features: ["适配度、评级、回测摘要", "五项评分进度", "净值和 MACD 图、区间", "指标网格与更新说明"],
      decision: "评分进度改为可扫描条形，双图用上下结构；所有数值不做移动端简化。"
    },
    "detail-red": {
      title: "详情 · 红利估值",
      summary: "红利基金同时显示综合得分、四锚评分、RSI、股债利差和对应红利指数面板。",
      features: ["综合得分与观察区", "一年分位、回撤、相对强弱、长期分位", "RSI 40/70 区间与回测", "对应红利指数切换和周线图"],
      decision: "把 PC 的宽评分矩阵改为卡片与分数带；RSI 图和回测摘要仍然完整。"
    },
    "detail-news": {
      title: "详情 · 主题新闻",
      summary: "主题基金的消息面解释页，保留标签、发布时间、原文链接和涨跌解读。",
      features: ["主题、资讯数量、发布时间倒序", "政策/价格/业绩/资金/机构标签", "与估算或净值的联动提示", "原文打开"],
      decision: "资讯正文保留摘要，点击原文跳到系统浏览器；手机不嵌入第三方页面。"
    },
    market: {
      title: "行情中心",
      summary: "九个指数、两市成交与涨跌家数、五档资金流和四类板块排行。",
      features: ["全部 9 个指数和分时/历史入口", "大盘资金、成交额、上涨/平盘/下跌", "主力/超大单/大单/中单/小单", "行业/风格/概念/地域板块与周期"],
      decision: "指数从横条变成两列网格；分类和周期使用可横向滚动的 Chip，保留全部筛选项。"
    },
    "market-index": {
      title: "指数详情",
      summary: "指数分时和近 1 月到近 5 年的历史走势，沿用桌面交易时段和来源说明。",
      features: ["分时 / 近1月 / 近3月 / 近半年 / 近1年 / 近3年 / 近5年", "点位、涨跌、数据时间和来源", "触摸读数", "返回行情或看板原位"],
      decision: "历史区间改为横向滚动；图表不改变桌面点位口径。"
    },
    futures: {
      title: "期货列表",
      summary: "外盘主力报价、分时迷你线、涨跌额、报价时间和自选顺序。",
      features: ["自选/全部品种、添加/移除", "5 秒前台刷新", "长按拖动排序、涨跌幅排序", "分时详情"],
      decision: "行内信息压缩为“品种 / 分时 / 最新价 / 涨跌”，点击进完整详情；拖动顺序在编辑态启用。"
    },
    "futures-detail": {
      title: "期货详情",
      summary: "最新报价、今开/最高/最低/参考价/振幅/持仓量，以及分时、五日、日/周/月 K。",
      features: ["五周期图表", "分时 MACD", "刷新和数据时间", "自选/移除"],
      decision: "深色模式在这里同样适用；图表横轴减少标签但保留交易时段刻度。"
    },
    me: {
      title: "我的",
      summary: "本地数据、备份、外观、刷新、小组件、使用指南、社群和关于更新统一收纳。",
      features: ["基金/持有/观察组/占用空间", "导出备份、导入持仓", "外观与刷新、数据与备份", "社群、支持、免责声明、检查更新"],
      decision: "PC 设置弹窗变为移动端分页面；菜单栏入口改为桌面小组件，数据目录改为系统分享/恢复点。"
    },
    "add-fund": {
      title: "添加基金",
      summary: "底部弹层保留看板上下文，支持代码、名称、拼音搜索和直接添加代码。",
      features: ["250ms 防抖搜索", "已添加状态", "直接添加六位代码", "当前观察组默认加入"],
      decision: "PC 的独立弹窗改为底部弹层；搜索结果和看板背景同时保留，避免丢上下文。"
    },
    "holding-edit": {
      title: "编辑持仓",
      summary: "在详情页上下文内填写份额和单位成本，实时预览金额和收益。",
      features: ["份额、单位成本、当前净值", "清空保存会清除持仓", "预览金额和收益", "取消/保存"],
      decision: "使用底部表单，键盘弹出时保持当前基金报价可见；校验文案与桌面一致。"
    },
    "board-actions": {
      title: "长按操作单",
      summary: "把 PC 右键菜单换成触摸友好的操作单，分组、温度卡和移除入口全部保留。",
      features: ["查看详情", "加入/移出 MACD 或红利", "生成温度卡", "编辑排序、移除基金"],
      decision: "长按行触发；分组勾选在操作单内完成，桌面右键菜单的语义不丢。"
    },
    "board-options": {
      title: "列与排序",
      summary: "表格视图的列显示、列顺序和排序统一放进底部设置层。",
      features: ["显示列开关（名称固定）", "全部列恢复", "列顺序编辑", "六种排序和添加顺序"],
      decision: "拖动列改为上下移动按钮，避免横向表格里长按表头的触控冲突。"
    },
    "import-holdings": {
      title: "持仓导入",
      summary: "保留 AI 模板、导入文件、粘贴文本、预览、覆盖选择和确认导入。",
      features: ["下载 AI 模板", "系统文件选择 / 粘贴文本", "格式错误提示", "覆盖已有份额和成本"],
      decision: "Android SAF 取代桌面路径选择；导入预览改成手机可读的纵向核对卡。"
    },
    "import-preview": {
      title: "导入预览",
      summary: "先看代码、份额、成本差异，再确认写入；失败不改变本地数据。",
      features: ["新增/已有数量", "逐只基金差异", "严格错误计数", "确认导入和取消"],
      decision: "表格改为“基金 + 当前值 → 导入值”的对比行；所有 6 位代码保留前导 0。"
    },
    "data-backup": {
      title: "数据与备份",
      summary: "完整 v4、便携 v3、持仓 TSV、系统分享和自动恢复点集中在一页。",
      features: ["导出完整备份 / 持仓备份", "导入备份预览和恢复确认", "最近恢复点", "存储占用与最后保存时间"],
      decision: "“打开数据目录”在 Android 改为恢复点和系统分享，避免让普通用户理解应用沙箱路径。"
    },
    "backup-preview": {
      title: "恢复备份预览",
      summary: "恢复前先展示备份范围、当前替换对象和自动恢复点。",
      features: ["完整 v4 / 便携 v3 版本标识", "基金数量、设置和快照覆盖范围", "当前看板将被替换", "确认恢复与取消"],
      decision: "备份恢复使用全屏确认页，确认前自动生成当前看板恢复点；与桌面恢复预览语义一致。"
    },
    "red-index": {
      title: "红利指数",
      summary: "四只红利指数的温度、估值矩阵、RSI、回测和海报导出完整迁移。",
      features: ["四只指数排名和温度", "PE/PB/股息率/股债利差/52周/RSI", "一周 RSI 与 40/70 回测", "导出全部海报"],
      decision: "宽矩阵保留横向滚动，详情卡单独纵向排列；海报改为系统分享。"
    },
    temperature: {
      title: "温度卡导出",
      summary: "选基金、预览 9:16 卡片、设置每页秒数，导出 PNG 或合并视频。",
      features: ["勾选导出基金、全选/清空", "温度预览与净值日", "每页 1–60 秒", "批量 PNG、单个合并 MP4、系统分享"],
      decision: "桌面选择目录改为 Android 分享面板；导出仍以同一个批次组织文件。"
    },
    widget: {
      title: "桌面小组件",
      summary: "把 PC 菜单栏的上证、涨跌幅和当日收益换成 Android 桌面组件。",
      features: ["2×2 资产组件、4×2 指数组件", "点数/涨跌幅/当日收益显示开关", "金额隐藏", "系统刷新与数据时间说明"],
      decision: "不伪造常驻菜单栏；数据由主 App 写入共享快照，受 Android 刷新预算限制。"
    },
    "usage-guide": {
      title: "使用向导",
      summary: "保留桌面三步批量导入、手动录入和行情查看的完整引导。",
      features: ["截图整理", "粘贴与预览", "核对并确认", "前往批量导入"],
      decision: "从侧栏入口改为“我的”和空态中的帮助入口；步骤卡纵向排列。"
    },
    settings: {
      title: "外观与刷新",
      summary: "主题、自动刷新和刷新口径集中展示，保留所有状态提示。",
      features: ["跟随系统 / 白色 / 黑色", "5/10/30/60 秒", "盘中估算与最新净值缓存说明", "请求去重和退避"],
      decision: "PC 设置中的菜单栏页替换为小组件页；其余设置语义不变。"
    },
    update: {
      title: "关于与更新",
      summary: "版本、项目链接、检查更新、下载安装和免责声明入口。",
      features: ["当前版本与构建", "检查更新", "下载进度、安装未知来源引导", "GitHub / Issues / 免责声明"],
      decision: "Android 使用系统安装器或商店更新；不自建常驻更新服务。"
    },
    disclaimer: {
      title: "免责声明",
      summary: "明确学习研究定位、第三方数据边界、许可与风险说明。",
      features: ["不构成投资建议或操作依据", "第三方公开接口的延迟与错误", "第三方组件与数据许可", "不提供交易、荐股或代客理财"],
      decision: "桌面设置中的免责声明单独成页，并可从“我的”和“关于与更新”进入。"
    },
    community: {
      title: "社群",
      summary: "QQ 群和微信群二维码、群号、复制和分享。",
      features: ["QQ 群 / 微信切换", "复制群号或微信号", "二维码预览", "保存/分享二维码"],
      decision: "同一部手机不能扫自己的屏幕，因此增加复制、分享和保存二维码，保留桌面扫码信息。"
    },
    support: {
      title: "支持开发",
      summary: "支付宝/微信赞赏码，保留自愿、不解锁功能和不收集支付信息的说明。",
      features: ["两种赞赏码", "保存/分享图片", "隐私与收款人核对提示"],
      decision: "移动端不能直接扫自己的屏幕，提供保存和系统分享；支付仍在支付宝/微信内完成。"
    },
    "stock-detail": {
      title: "股票走势",
      summary: "基金重仓股的日线走势，支持近1月到全部。",
      features: ["近1月/3月/6月/1年/3年/5年/全部", "前复权/价格日线", "触摸读数", "失败重试"],
      decision: "PC 的弹窗变成全屏二级页，图表与周期控件适合手机阅读。"
    },
    empty: {
      title: "空看板",
      summary: "首次启动、清空数据或搜索无结果时的下一步引导。",
      features: ["添加第一只基金", "从备份导入", "查看使用向导", "不强制登录或引导页"],
      decision: "保留桌面“先添加或导入”的行动入口；移动端增加系统文件导入。"
    },
    offline: {
      title: "弱网与过期数据",
      summary: "保留旧数据、显示截至时间，并提供重新连接后的补拉。",
      features: ["离线黄色横幅", "过期数据时间戳", "单只基金失败不阻塞整页", "手动重试"],
      decision: "移动端不伪装实时；后台暂停，回前台补拉一次。"
    }
  };

  const SCREEN_ORDER = SCREEN_GROUPS.flatMap((group) => group.items.map(([id]) => id));
  const SCREEN_PARENT = {
    "board-holdings": "board-all",
    "board-macd": "board-all",
    "board-red": "board-all",
    "board-table": "board-all",
    "board-actions": "board-all",
    "board-options": "board-table",
    "add-fund": "board-all",
    "detail-holdings": "board-all",
    "detail-estimate": "detail-holdings",
    "detail-history": "detail-holdings",
    "detail-returns": "detail-holdings",
    "detail-profile": "detail-holdings",
    "detail-observation": "detail-holdings",
    "detail-red": "detail-holdings",
    "detail-news": "detail-holdings",
    "holding-edit": "detail-holdings",
    "stock-detail": "detail-holdings",
    "market": "board-all",
    "market-index": "market",
    "futures": "board-all",
    "futures-detail": "futures",
    "me": "board-all",
    "import-holdings": "data-backup",
    "import-preview": "import-holdings",
    "data-backup": "me",
    "backup-preview": "data-backup",
    "red-index": "board-red",
    "temperature": "board-red",
    "widget": "me",
    "usage-guide": "me",
    "settings": "me",
    "update": "me",
    "disclaimer": "me",
    "community": "me",
    "support": "me",
    "empty": "board-all",
    "offline": "board-all"
  };

  const state = {
    screen: "board-all",
    theme: "light",
    amountHidden: false,
    history: []
  };

  function statusBar() {
    return `
      <div class="statusbar">
        <span>9:41</span>
        <span class="status-right">
          <svg viewBox="0 0 20 14" fill="currentColor" stroke="none"><rect x="0" y="9" width="3" height="5" rx="1"/><rect x="4.5" y="6.5" width="3" height="7.5" rx="1"/><rect x="9" y="4" width="3" height="10" rx="1"/><rect x="13.5" y="1" width="3" height="13" rx="1"/></svg>
          <svg viewBox="0 0 20 14" fill="none"><path d="M1.5 5.5a12 12 0 0 1 17 0M4.5 8.5a8 8 0 0 1 11 0M8 11.4a3.2 3.2 0 0 1 4 0"/></svg>
          <svg viewBox="0 0 26 13" fill="none"><rect x=".5" y=".5" width="21" height="12" rx="3.5" stroke="currentColor" opacity=".55"/><rect x="2.5" y="2.5" width="15" height="8" rx="2" fill="currentColor" stroke="none"/><path d="M23.5 4.5v4" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" opacity=".55"/></svg>
        </span>
      </div>`;
  }

  function gesture() {
    return `<span class="android-gesture"></span>`;
  }

  function tabBar(active) {
    const items = [
      ["board", "看板", "board"],
      ["market", "行情", "market"],
      ["futures", "期货", "futures"],
      ["me", "我的", "user"]
    ];
    return `
      <nav class="bottom-tabs" aria-label="主导航">
        ${items.map(([id, label, iconName]) => `
          <button class="bottom-tab ${active === id ? "active" : ""}" data-nav="${id}" aria-current="${active === id ? "page" : "false"}">
            ${icon(iconName)}<span>${label}</span>
          </button>`).join("")}
      </nav>`;
  }

  function appShell(body, { activeTab = "", root = true } = {}) {
    return `
      <div class="screen">
        ${statusBar()}
        <div class="screen-body">${body}</div>
        ${root ? tabBar(activeTab) : ""}
        ${gesture()}
      </div>`;
  }

  function backNav(title, { subtitle = "", parent = "", actions = "", backLabel = "" } = {}) {
    return `
      <div class="nav-head">
        <div style="display:flex;align-items:center;gap:9px;min-width:0">
          <button class="back" data-nav="${parent || "back"}" aria-label="返回">
            ${icon("chevron-left")}<span>${backLabel || "返回"}</span>
          </button>
          <div style="min-width:0">
            <div class="title">${title}</div>
            ${subtitle ? `<div class="subtitle">${subtitle}</div>` : ""}
          </div>
        </div>
        <div class="actions">${actions}</div>
      </div>`;
  }

  function topBar(title, subtitle, actions = "") {
    return `
      <header class="topbar">
        <div>
          <h1>${title}</h1>
          <div class="subtitle">${subtitle}</div>
        </div>
        <div class="topbar-actions">${actions}</div>
      </header>`;
  }

  function iconButton(name, { label = "", variant = "", action = "", nav = "" } = {}) {
    return `<button class="icon-button ${variant}" ${nav ? `data-nav="${nav}"` : `data-action="${action}"`} aria-label="${label || name}">${icon(name)}</button>`;
  }

  function filterChips(active = "all", counts = { all: 8, holding: 8, macd: 1, red: 1 }) {
    const items = [
      ["all", "全部自选", "board-all"],
      ["holding", "我的持仓", "board-holdings"],
      ["macd", "MACD 观察", "board-macd"],
      ["red", "红利观察", "board-red"]
    ];
    return `
      <div class="filter-row" role="tablist" aria-label="看板筛选">
        ${items.map(([id, label, nav]) => `
          <button class="filter-chip ${active === id ? "active" : ""}" role="tab" aria-selected="${active === id}" data-nav="${nav}">
            ${label}<b>${counts[id]}</b>
          </button>`).join("")}
      </div>`;
  }

  function smoothPath(values, width, height, pad = 3, minValue, maxValue) {
    if (!values.length) return "";
    const min = minValue == null ? Math.min(...values) : minValue;
    const max = maxValue == null ? Math.max(...values) : maxValue;
    const span = Math.max(1, max - min);
    const points = values.map((value, index) => {
      const x = pad + (index / Math.max(1, values.length - 1)) * (width - pad * 2);
      const y = height - pad - ((value - min) / span) * (height - pad * 2);
      return [x, y];
    });
    let path = `M${points[0][0].toFixed(1)} ${points[0][1].toFixed(1)}`;
    for (let index = 1; index < points.length; index += 1) {
      const [x0, y0] = points[index - 1];
      const [x1, y1] = points[index];
      const mid = (x0 + x1) / 2;
      path += ` C${mid.toFixed(1)} ${y0.toFixed(1)} ${mid.toFixed(1)} ${y1.toFixed(1)} ${x1.toFixed(1)} ${y1.toFixed(1)}`;
    }
    return path;
  }

  function sparkline(values, color, { width = 58, height = 25, fill = false } = {}) {
    const min = Math.min(...values);
    const max = Math.max(...values);
    const path = smoothPath(values, width, height, 2, min, max);
    return `<svg class="spark" viewBox="0 0 ${width} ${height}" preserveAspectRatio="none" aria-hidden="true">
      ${fill ? `<path d="${path} L${width - 2} ${height} L2 ${height} Z" fill="${color}" opacity=".11" stroke="none"/>` : ""}
      <path d="${path}" fill="none" stroke="${color}" stroke-width="1.8" stroke-linecap="round"/>
    </svg>`;
  }

  function lineChart(values, {
    width = 360,
    height = 150,
    color = "#3d63d6",
    fill = false,
    baseline = null,
    labels = [],
    digits = 2,
    grid = true
  } = {}) {
    const valuesForRange = baseline == null ? values : [...values, baseline];
    const min = Math.min(...valuesForRange);
    const max = Math.max(...valuesForRange);
    const span = Math.max(1e-6, max - min);
    const lo = min - span * 0.12;
    const hi = max + span * 0.12;
    const path = smoothPath(values, width, height - 15, 3, lo, hi);
    const baselineY = baseline == null
      ? null
      : height - 15 - ((baseline - lo) / (hi - lo)) * (height - 21);
    const gradientId = `grad-${Math.random().toString(36).slice(2, 8)}`;
    return `<svg class="chart-svg" viewBox="0 0 ${width} ${height}" preserveAspectRatio="none" role="img" aria-label="走势图">
      <defs><linearGradient id="${gradientId}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${color}" stop-opacity=".2"/><stop offset="1" stop-color="${color}" stop-opacity="0"/></linearGradient></defs>
      ${grid ? `<g stroke="var(--line-soft)" stroke-width=".8">
        <line x1="0" y1="${(height - 15) * .18}" x2="${width}" y2="${(height - 15) * .18}"/>
        <line x1="0" y1="${(height - 15) * .42}" x2="${width}" y2="${(height - 15) * .42}"/>
        <line x1="0" y1="${(height - 15) * .66}" x2="${width}" y2="${(height - 15) * .66}"/>
      </g>` : ""}
      ${baselineY == null ? "" : `<line x1="0" y1="${baselineY}" x2="${width}" y2="${baselineY}" stroke="var(--faint)" stroke-width=".8" stroke-dasharray="4 3"/>`}
      ${fill ? `<path d="${path} L${width - 3} ${height - 15} L3 ${height - 15} Z" fill="url(#${gradientId})" stroke="none"/>` : ""}
      <path d="${path}" fill="none" stroke="${color}" stroke-width="1.9" stroke-linecap="round"/>
      ${labels.length ? `<g fill="var(--faint)" font-size="7">
        ${labels.map((label, index) => {
          const x = labels.length === 1 ? 3 : 3 + (index / (labels.length - 1)) * (width - 6);
          return `<text x="${x}" y="${height - 1}" text-anchor="${index === 0 ? "start" : index === labels.length - 1 ? "end" : "middle"}">${label}</text>`;
        }).join("")}
      </g>` : ""}
    </svg>`;
  }

  function macdChart(values, labels) {
    const width = 360;
    const height = 105;
    const path = smoothPath(values, width, 48, 3);
    const bars = Array.from({ length: 34 }, (_, index) => {
      const size = 4 + ((index * 7) % 19);
      return `<rect x="${index * 10.5}" y="${size % 2 ? 58 : 76 - size}" width="6" height="${size}" rx="1" fill="${size % 2 ? "var(--up)" : "var(--down)"}" opacity=".55"/>`;
    }).join("");
    return `<svg class="chart-svg" viewBox="0 0 ${width} ${height}" preserveAspectRatio="none" role="img" aria-label="MACD 图">
      <g stroke="var(--line-soft)" stroke-width=".8"><line x1="0" y1="22" x2="${width}" y2="22"/><line x1="0" y1="38" x2="${width}" y2="38"/><line x1="0" y1="54" x2="${width}" y2="54"/></g>
      <path d="${path}" fill="none" stroke="var(--brand)" stroke-width="1.8"/>
      <g transform="translate(0 5)">${bars}</g>
      <g fill="var(--faint)" font-size="7">
        ${labels.map((label, index) => `<text x="${index === 0 ? 2 : index === labels.length - 1 ? width - 2 : (index / (labels.length - 1)) * width}" y="${height - 1}" text-anchor="${index === 0 ? "start" : index === labels.length - 1 ? "end" : "middle"}">${label}</text>`).join("")}
      </g>
    </svg>`;
  }

  function candleChart() {
    let bars = "";
    for (let index = 0; index < 28; index += 1) {
      const x = 8 + index * 12.3;
      const base = 55 + Math.sin(index * .7) * 19 + (index > 18 ? -12 : 0);
      const up = index % 3 !== 1;
      const body = 7 + ((index * 5) % 18);
      bars += `<line x1="${x}" y1="${base - 11}" x2="${x}" y2="${base + body + 11}" stroke="${up ? "var(--up)" : "var(--down)"}" stroke-width="1" opacity=".55"/>
        <rect x="${x - 3}" y="${up ? base : base + 2}" width="6" height="${body}" rx="1" fill="${up ? "var(--up)" : "var(--down)"}" opacity=".5"/>`;
    }
    return `<svg class="chart-svg" viewBox="0 0 360 150" preserveAspectRatio="none" role="img" aria-label="K 线图">
      <g stroke="var(--line-soft)" stroke-width=".8"><line x1="0" y1="30" x2="360" y2="30"/><line x1="0" y1="70" x2="360" y2="70"/><line x1="0" y1="110" x2="360" y2="110"/></g>
      ${bars}
      <g fill="var(--faint)" font-size="7"><text x="2" y="146">08-28</text><text x="292" y="146" text-anchor="end">11-27</text></g>
    </svg>`;
  }

  function hero(fundSummary = true) {
    return `
      <section class="hero">
        <div class="hero-top">
          <span class="hero-label">${icon(state.amountHidden ? "eye-off" : "eye")}总资产（元）</span>
          <button class="hero-tag" data-action="toggle-amount">${state.amountHidden ? "显示金额" : "点击隐藏"}</button>
        </div>
        <div class="hero-value money">${state.amountHidden ? "••••••" : "¥179,808.10"}</div>
        <div class="hero-meta">
          <span>最近交易日收益 <b class="money">${state.amountHidden ? "••••" : "+6,494.72"}</b></span>
          <span>收益率 <b>+7.86%</b></span>
        </div>
        <div class="hero-foot"><span>数据截至 11-29 23:12</span><span>8 只基金 · 8 只持仓</span></div>
      </section>
      <div class="metric-grid" style="margin-top:8px">
        <div class="metric-card"><label>持有收益</label><b class="up money">${state.amountHidden ? "••••" : "+13,108.10"}</b></div>
        <div class="metric-card"><label>总成本</label><b class="money">${state.amountHidden ? "••••" : "166,700.00"}</b></div>
        <div class="metric-card"><label>持有收益率</label><b class="up">+7.86%</b></div>
      </div>`;
  }

  function indexStrip(limit = 3) {
    return `
      <div class="section-head"><h3>市场指数 <span>北京时间</span></h3><button class="link" data-nav="market">全部</button></div>
      <div class="index-strip">
        ${INDICES.slice(0, limit).map((item, index) => `
          <button class="index-card" data-nav="market-index" aria-label="查看${item.name}详情">
            <div class="name">${item.name}${icon("arrow-up-right")}</div>
            <div class="value up">${item.value}</div>
            <div class="change up"><span>${item.rate}</span><span>${item.change}</span></div>
            <div class="stamp">${item.stamp}</div>
          </button>`).join("")}
      </div>`;
  }

  function fundCard(fund, { observation = false } = {}) {
    if (observation) {
      const isRed = fund.groups.includes("red");
      const score = isRed ? fund.redTotal : fund.macdScore;
      const label = isRed ? fund.redLevel : fund.macdGrade;
      const note = isRed ? fund.redAdvice : fund.macdRecommendation;
      return `
        <button class="fund-card observation" data-nav="${isRed ? "detail-red" : "detail-observation"}" data-fund="${fund.code}">
          <div class="fund-main">
            <div class="fund-name">${fund.name}</div>
            <div class="fund-meta"><span>${fund.code}</span><span class="tag group-tag">${isRed ? "红利观察" : "MACD 观察"}</span><span>${fund.kind}</span></div>
            <div class="fund-meta" style="margin-top:5px"><span>持有 ¥${money(fund.value)}</span><span class="${tone(fund.profit)}">${signed(fund.profit)}</span></div>
          </div>
          <div class="observation-score">
            <strong class="${isRed ? "flat" : "up"}">${isRed ? signed(score, 0) : score.toFixed(1)}</strong>
            <span>${isRed ? "综合得分" : "适配度"}</span>
            <em class="${isRed ? "warm" : ""}">${label}</em>
            <span style="margin-top:4px">${note}</span>
          </div>
        </button>`;
    }
    return `
      <button class="fund-card" data-nav="detail-holdings" data-fund="${fund.code}">
        <div class="fund-main">
          <div class="fund-name">${fund.name}</div>
          <div class="fund-meta">
            <span>${fund.code}</span>
            ${fund.groups.includes("red") ? `<span class="tag group-tag">红利</span>` : ""}
            ${fund.groups.includes("macd") ? `<span class="tag group-tag">MACD</span>` : ""}
            <span>估值 <b class="${tone(fund.estimateRate)}">${percent(fund.estimateRate)}</b></span>
          </div>
        </div>
        ${sparkline(fund.spark, fund.estimateRate >= 0 ? "var(--up)" : "var(--down)")}
        <div class="fund-value">
          <b class="money">${state.amountHidden ? "••••" : money(fund.value)}</b>
          <span class="${tone(fund.dayProfit)} money">${state.amountHidden ? "••••" : signed(fund.dayProfit)}</span>
          <small>${fund.estimateTime} 估算</small>
        </div>
      </button>`;
  }

  function refreshLine() {
    return `<div class="refresh-line">${icon("refresh")}<span>10 秒后自动刷新 · 下拉立即更新</span></div>`;
  }

  function boardBody(filter = "all", { overlay = "", extraBottom = "" } = {}) {
    const activeFunds = filter === "red"
      ? FUNDS.filter((fund) => fund.groups.includes("red"))
      : filter === "macd"
        ? FUNDS.filter((fund) => fund.groups.includes("macd"))
        : filter === "holdings"
          ? FUNDS.filter((fund) => fund.shares)
          : FUNDS;
    const title = filter === "holdings" ? "我的持仓" : filter === "macd" ? "MACD 观察" : filter === "red" ? "红利观察" : "看板";
    const observation = filter === "macd" || filter === "red";
    const group = filter === "macd" ? "macd" : "red";
    const groupFunds = group === "macd" ? FUNDS.filter((fund) => fund.groups.includes("macd")) : FUNDS.filter((fund) => fund.groups.includes("red"));
    const groupValue = groupFunds.reduce((sum, fund) => sum + (fund.value || 0), 0);
    const groupProfit = groupFunds.reduce((sum, fund) => sum + (fund.profit || 0), 0);
    const buckets = group === "macd"
      ? [["优先适配", 1], ["适配", 0], ["有条件适配", 0], ["不推荐", 0]]
      : [["加仓区", 0], ["定投区", 0], ["持有区", 0], ["观察区", 1], ["减仓区", 0]];
    let content = "";
    if (observation) {
      content += `
        <div class="group-summary">
          <div class="group-summary-card primary"><label>组内持有金额</label><b class="money">${state.amountHidden ? "••••" : `¥${money(groupValue)}`}</b></div>
          <div class="group-summary-card"><label>组内持有收益</label><b class="${tone(groupProfit)} money">${state.amountHidden ? "••••" : signed(groupProfit)}</b></div>
        </div>
        <div class="bucket-strip">
          ${buckets.map(([label, count]) => `<span class="bucket">${label}<b>${count}</b></span>`).join("")}
        </div>`;
    } else {
      content += hero();
    }
    content += `<div class="spacer-12"></div>${indexStrip(3)}`;
    if (filter === "red") {
      content += `<div class="spacer-12"></div>
        <div class="segmented blue">
          <button class="active" data-nav="board-red">红利基金</button>
          <button data-nav="red-index">红利指数</button>
        </div>`;
    }
    if (filter === "macd") {
      content += `<div class="spacer-12"></div><div class="section-head"><h3>观察基金 <span>1 只</span></h3><button class="link" data-action="open-guide">评分说明</button></div>`;
    } else if (filter === "red") {
      content += `<div class="spacer-12"></div><div class="section-head"><h3>观察基金 <span>1 只</span></h3><button class="link" data-nav="temperature">温度卡</button></div>`;
    } else {
      content += `<div class="spacer-12"></div><div class="section-head"><h3>我的自选 <span>${activeFunds.length} 只</span></h3><button class="link" data-nav="board-table">表格视图</button></div>`;
    }
    content += `<div class="fund-list">${activeFunds.map((fund) => fundCard(fund, { observation })).join("")}</div>`;
    if (filter === "all") {
      content += `<div style="height:8px"></div><button class="view-more" data-nav="board-table">${icon("table")}查看全部 8 只 · 表格视图</button>`;
    }
    if (filter === "macd") {
      content += `<div class="spacer-12"></div>
        <section class="card pad">
          <div class="card-title"><div><h3>评分口径</h3><p>由历史净值自动计算，无需导入评分文件</p></div><span class="status-pill">研究记录</span></div>
          <div class="metric-tiles" style="margin-top:10px">
            <div class="metric-tile"><span>优先适配</span><b>回测超额与回撤改善突出</b></div>
            <div class="metric-tile"><span>有条件适配</span><b>胜率或波动空间一般</b></div>
          </div>
          <p class="chart-note" style="margin-top:8px">适配度、区间收益、最大回撤和已平仓胜率在基金详情“观察数据”中完整展开。</p>
        </section>`;
    }
    if (filter === "red") {
      content += `<div class="spacer-12"></div>
        <div class="section-head"><h3>红利指数估值 <span>截至 12-02</span></h3><button class="link" data-nav="red-index">完整指数</button></div>
        <div class="card pad">
          <div class="card-title">
            <div><h3>红利低波</h3><p>H30269 · 温度 54.1 · 观察区</p></div>
            <span class="status-pill">观察区</span>
          </div>
          <div class="metric-tiles" style="margin-top:10px">
            <div class="metric-tile"><span>PE</span><b>8.75</b><em>10 年 99.3%</em></div>
            <div class="metric-tile"><span>股息率</span><b>4.50%</b><em>股债利差 9.86pp</em></div>
          </div>
          <div style="margin-top:10px">${lineChart([54, 59, 55, 58, 60, 57, 56, 54, 53, 55, 52, 54, 51, 49, 52, 54], { height: 78, fill: true, labels: ["2019", "2021", "2023", "2026"], grid: false, color: "var(--warn)" })}</div>
          <div class="chart-note">周线 RSI(14) 54.1 · 中性区 · 40 布局 / 70 止盈仅作观察阈值</div>
        </div>`;
    }
    content += refreshLine();
    content += extraBottom;
    return `
      <div class="scroll-area with-tabs">
        ${topBar(title, filter === "all" ? "11 月 29 日 · 周六 · A 股休市" : filter === "macd" ? "组内 1 只 · 观察数据更新至 11-27" : filter === "red" ? "组内 1 只 · 红利指数更新至 12-02" : "8 只持有 · 数据截至 11-29 23:12", `
          ${iconButton(state.amountHidden ? "eye-off" : "eye", { action: "toggle-amount", label: "隐藏金额" })}
          ${iconButton("plus", { variant: "primary", nav: "add-fund", label: "添加基金" })}
        `)}
        ${filterChips(filter === "holdings" ? "holding" : filter)}
        <div class="pad">${content}</div>
      </div>
      ${overlay}`;
  }

  function boardScreen(filter = "all", options = {}) {
    return appShell(boardBody(filter, options), { activeTab: "board", root: true });
  }

  function boardTableBody({ overlay = "" } = {}) {
    return `
      <div class="scroll-area with-tabs">
        ${topBar("看板", "11 月 29 日 · 周六 · A 股休市", `
          ${iconButton(state.amountHidden ? "eye-off" : "eye", { action: "toggle-amount", label: "隐藏金额" })}
          ${iconButton("plus", { variant: "primary", nav: "add-fund", label: "添加基金" })}
        `)}
        ${filterChips("all")}
        <div class="pad">
          <div class="table-toolbar">
            <span class="count">8 只基金 · 表格视图</span>
            <div class="table-tools">
              <button class="table-tool" data-nav="board-options">${icon("sliders")}显示列</button>
              <button class="table-tool" data-nav="board-options">${icon("sort")}排序</button>
              <button class="table-tool" data-nav="board-all">${icon("cards")}卡片</button>
            </div>
          </div>
          <div class="table-wrap">
            <table class="fund-table">
              <thead><tr>
                <th>基金名称 / 代码</th><th>持有金额</th><th>持有收益</th><th>收益率</th><th>估算涨跌</th><th>日收益</th><th>净值</th><th>净值涨跌</th><th>估算时间</th>
              </tr></thead>
              <tbody>
                ${FUNDS.map((fund) => `
                  <tr data-nav="detail-holdings" data-fund="${fund.code}">
                    <td><div class="name-cell"><i></i><div><span>${fund.name}</span><small>${fund.code} · ${fund.kind}</small></div></div></td>
                    <td class="money">${state.amountHidden ? "••••" : money(fund.value)}</td>
                    <td class="${tone(fund.profit)} money">${state.amountHidden ? "••••" : signed(fund.profit)}</td>
                    <td class="${tone(fund.profitRate)}">${percent(fund.profitRate)}</td>
                    <td class="${tone(fund.estimateRate)}">${percent(fund.estimateRate)}</td>
                    <td class="${tone(fund.dayProfit)} money">${state.amountHidden ? "••••" : signed(fund.dayProfit)}</td>
                    <td>${fund.nav.toFixed(4)}</td>
                    <td class="${tone(fund.navRate)}">${percent(fund.navRate)}</td>
                    <td>${fund.estimateTime}</td>
                  </tr>`).join("")}
              </tbody>
            </table>
          </div>
          <p class="table-note">${icon("info")}名称列固定，左右滑动查看全部字段；长按行仍可打开分组和移除。</p>
          ${refreshLine()}
        </div>
      </div>
      ${overlay}`;
  }

  function addFundSheet() {
    return `
      <div class="sheet-backdrop" data-close-sheet="1">
        <section class="bottom-sheet" style="max-height:84%" role="dialog" aria-modal="true" aria-label="添加基金">
          <div class="sheet-handle"></div>
          <div class="sheet-head">
            <div><h2>添加基金</h2><p>搜索代码、名称或拼音；也可直接输入六位代码</p></div>
            <button class="sheet-close" data-close-sheet="1" aria-label="关闭">${icon("close")}</button>
          </div>
          <label class="search-box">${icon("search")}<input id="fund-search" placeholder="搜索沪深300、半导体或基金代码" autocomplete="off"><span style="color:var(--brand);font-size:9px;font-weight:650">搜索</span></label>
          <div style="display:flex;gap:6px;margin-top:9px">
            <button class="mini-chip active" data-action="fill-search" data-value="沪深300">沪深300</button>
            <button class="mini-chip" data-action="fill-search" data-value="红利">红利</button>
            <button class="mini-chip" data-action="fill-search" data-value="半导体">半导体</button>
          </div>
          <div style="margin-top:10px">
            <div class="section-head"><h3>搜索结果</h3><span class="link">250ms 防抖</span></div>
            <div>
              ${[
                ["110020", "易方达沪深300ETF联接A", "指数型-股票 · 易方达基金", "已添加"],
                ["000961", "天弘沪深300ETF联接A", "指数型-股票 · 天弘基金", "添加"],
                ["000051", "华夏沪深300ETF联接A", "指数型-股票 · 华夏基金", "添加"]
              ].map(([code, name, meta, action]) => `
                <div class="search-result">
                  <span class="search-logo">${name.slice(0, 1)}</span>
                  <div class="search-info"><b>${name}</b><span>${code} · ${meta}</span></div>
                  <span class="search-action ${action === "已添加" ? "added" : ""}">${action}</span>
                </div>`).join("")}
            </div>
          </div>
          <div class="info-banner" style="margin-top:10px">${icon("info")}添加基金只会加入自选；填写份额和成本请进入基金详情，或使用“我的 → 批量导入持仓”。</div>
        </section>
      </div>`;
  }

  function actionsSheet() {
    const fund = FUNDS.find((item) => item.code === "090010");
    return `
      <div class="sheet-backdrop" data-close-sheet="1">
        <section class="bottom-sheet action-sheet" role="dialog" aria-modal="true" aria-label="基金操作">
          <div class="sheet-handle"></div>
          <div class="sheet-head">
            <div><h2>${fund.name}</h2><p>${fund.code} · 长按操作单</p></div>
            <button class="sheet-close" data-close-sheet="1" aria-label="关闭">${icon("close")}</button>
          </div>
          <div class="action-list">
            <button class="action-row" data-nav="detail-red">${icon("chart")}<span>查看基金详情</span>${icon("chevron-right")}</button>
            <button class="action-row">${icon("group")}<span>加入 MACD 观察</span><span class="checkmark">○</span></button>
            <button class="action-row">${icon("group")}<span>移出红利观察</span><span class="checkmark">✓</span></button>
            <button class="action-row" data-nav="temperature">${icon("file")}<span>生成温度卡</span>${icon("chevron-right")}</button>
            <button class="action-row" data-nav="board-options">${icon("sort")}<span>编辑排序</span>${icon("chevron-right")}</button>
            <button class="action-row danger">${icon("trash")}<span>移除基金</span>${icon("chevron-right")}</button>
          </div>
          <button class="btn ghost block" style="margin-top:8px" data-close-sheet="1">取消</button>
        </section>
      </div>`;
  }

  function optionsSheet() {
    const columns = ["基金名称", "代码", "估算涨跌", "日收益", "持有金额", "持有收益", "持有收益率", "估算时间", "净值 / 万份", "净值日", "净值涨跌", "估算净值"];
    return `
      <div class="sheet-backdrop" data-close-sheet="1">
        <section class="bottom-sheet" role="dialog" aria-modal="true" aria-label="双列与排序">
          <div class="sheet-handle"></div>
          <div class="sheet-head">
            <div><h2>列与排序</h2><p>名称固定显示，其余列可开关和上下移动</p></div>
            <button class="sheet-close" data-close-sheet="1" aria-label="关闭">${icon("close")}</button>
          </div>
          <div class="option-block card" style="padding:0">
            <div style="padding:12px 12px 7px"><h3>显示列</h3></div>
            <div class="option-list" style="padding:0 12px 10px">
              ${columns.map((column, index) => `
                <div class="option-row">
                  <span class="check ${index < 9 || index === 10 ? "on" : ""}">${index < 9 || index === 10 ? "✓" : ""}</span>
                  <span>${column}${index === 0 ? "（固定）" : ""}</span>
                  ${index === 0 ? "" : `<span class="drag-handle">${icon("grip")}</span>`}
                </div>`).join("")}
            </div>
          </div>
          <div class="spacer-12"></div>
          <div class="option-block card" style="padding:0">
            <div style="padding:12px 12px 7px"><h3>排序</h3></div>
            <div class="option-list" style="padding:0 12px 10px">
              ${["添加顺序", "估算涨跌 ↓", "日收益", "持有金额", "持有收益", "持有收益率", "净值涨跌"].map((label, index) => `
                <div class="option-row"><span class="check ${index === 0 ? "on" : ""}">${index === 0 ? "✓" : ""}</span><span>${label}</span></div>`).join("")}
            </div>
          </div>
          <div class="bottom-sheet-actions" style="display:flex;gap:8px;margin-top:12px">
            <button class="btn ghost" style="flex:1" data-close-sheet="1">取消</button>
            <button class="btn primary" style="flex:1" data-close-sheet="1">应用</button>
          </div>
        </section>
      </div>`;
  }

  function addFundScreen() {
    return appShell(boardBody("all", { overlay: addFundSheet() }), { activeTab: "board", root: true });
  }

  function boardActionsScreen() {
    return appShell(boardBody("red", { overlay: actionsSheet() }), { activeTab: "board", root: true });
  }

  function boardOptionsScreen() {
    return appShell(boardTableBody({ overlay: optionsSheet() }), { activeTab: "board", root: true });
  }

  const DETAIL_TABS = [
    ["holdings", "持仓明细"],
    ["estimate", "盘中估算"],
    ["history", "历史净值"],
    ["returns", "累计收益"],
    ["profile", "基金概况"],
    ["observation", "观察数据"],
    ["news", "主题新闻"]
  ];

  function detailTabs(active, fund) {
    const tabs = DETAIL_TABS.filter(([id]) => {
      if (id === "observation") return Boolean(fund.groups.length);
      if (id === "news") return Boolean(fund.theme);
      return true;
    });
    return `
      <div class="detail-tabs sticky" role="tablist" aria-label="基金详情">
        ${tabs.map(([id, label]) => `
          <button class="detail-tab ${active === id ? "active" : ""}" data-nav="${id === "observation" && fund.groups.includes("red") && !fund.groups.includes("macd") ? "detail-red" : `detail-${id}`}" data-fund="${fund.code}" role="tab" aria-selected="${active === id}">${label}</button>`).join("")}
      </div>`;
  }

  function detailQuoteCards(fund) {
    return `
      <div class="quote-grid">
        <section class="quote-card">
          <div class="label">最新净值</div>
          <div class="quote-value"><strong>${fund.nav.toFixed(4)}</strong><em class="${tone(fund.navRate)}">${percent(fund.navRate)}</em></div>
          <div class="quote-note">${fund.navDay} · 天天基金</div>
        </section>
        <section class="quote-card">
          <div class="label">盘中估算 <span class="badge">周末休市</span></div>
          <div class="quote-value"><strong>${fund.estimateValue.toFixed(4)}</strong><em class="${tone(fund.estimateRate)}">${percent(fund.estimateRate)}</em></div>
          <div class="quote-note">${fund.estimateTime} · ${fund.estimateSource}</div>
        </section>
      </div>`;
  }

  function detailPosition(fund) {
    return `
      <section class="card position-card">
        <div class="position-head">
          <div><h3>本地持仓</h3><p>只保存在这台 Android 设备 · 最近净值 ${fund.navDay}</p></div>
          <button class="link" data-nav="holding-edit" style="font-size:9px;color:var(--brand);font-weight:650">编辑</button>
        </div>
        <div class="position-stats" style="grid-template-columns:repeat(4,1fr)">
          <div class="position-stat"><span>持有份额</span><b>${money(fund.shares)}</b><em>份</em></div>
          <div class="position-stat"><span>单位成本</span><b>${fund.cost.toFixed(4)}</b><em>元</em></div>
          <div class="position-stat"><span>持有金额</span><b class="money">${state.amountHidden ? "••••" : `¥${money(fund.value)}`}</b></div>
          <div class="position-stat"><span>持有收益</span><b class="${tone(fund.profit)} money">${state.amountHidden ? "••••" : signed(fund.profit)}</b></div>
        </div>
      </section>`;
  }

  function detailBody(fund, active, content, { overlay = "", cta = true } = {}) {
    return `
      <div class="scroll-area detail" style="padding-bottom:${cta ? 88 : 28}px">
        ${backNav("基金详情", {
          subtitle: "公开数据 · 本地持仓",
          parent: fund.groups.includes("red") ? "board-red" : fund.groups.includes("macd") ? "board-macd" : "board-all",
          actions: `${iconButton("share", { action: "share", label: "分享" })}${iconButton("more", { action: "detail-more", label: "更多" })}`
        })}
        <div class="detail-title">
          <h2>${fund.name}</h2>
          <p>${fund.code} · ${fund.kind}${fund.theme ? ` · ${fund.theme}主题` : ""}</p>
          ${fund.groups.length ? `<p class="group-caption">${fund.groups.map((group) => group === "macd" ? "MACD 观察" : "红利观察").join(" · ")}</p>` : ""}
        </div>
        <div class="pad">
          ${detailQuoteCards(fund)}
          <div class="spacer-8"></div>
          ${detailPosition(fund)}
        </div>
        ${detailTabs(active, fund)}
        <div class="pad" style="padding-top:12px">${content}</div>
      </div>
      ${cta ? `<div class="bottom-cta"><button class="btn ghost" data-nav="holding-edit">${icon("edit")}编辑持仓</button><button class="btn primary" data-nav="board-actions">${icon("group")}分组与操作</button></div>` : ""}
      ${overlay}`;
  }

  function detailApp(fund, active, content, options = {}) {
    return appShell(detailBody(fund, active, content, options), { root: false });
  }

  function holdingsContent(fund) {
    const holdings = [
      ["长鑫科技", "688825", "股票", "0.05%", "+5.33%"],
      ["宁德时代", "300750", "股票", "0.02%", "−0.46%"],
      ["中际旭创", "300308", "股票", "0.02%", "+1.80%"],
      ["贵州茅台", "600519", "股票", "0.02%", "−0.53%"],
      ["中国神华", "601088", "股票", "0.02%", "−2.40%"],
      ["紫金矿业", "601899", "股票", "0.01%", "−0.93%"],
      ["招商银行", "600036", "股票", "0.01%", "−0.92%"]
    ];
    return `
      <section class="card pad">
        <div class="card-title">
          <div><h3>公开披露的持仓</h3><p>披露期 2026-09-30 · 天天基金 · 最新 ${fund.estimateTime}</p></div>
          <div class="side"><button class="link" data-action="refresh">${icon("refresh")}刷新</button></div>
        </div>
        <div style="margin-top:9px">
          <div class="disclosure-row header"><span>名称</span><span>代码</span><span>占净值</span><span>日涨跌</span></div>
          ${holdings.map(([name, code, type, weight, change], index) => `
            <button class="disclosure-row" data-nav="stock-detail" style="width:100%;border-left:0;border-right:0;border-top:0;background:transparent;text-align:left">
              <span class="stock">${name}</span><span>${code}</span><span class="r">${weight}</span><span class="r ${change.startsWith("+") ? "up" : "down"}">${change}</span>
            </button>`).join("")}
        </div>
        <div style="margin-top:10px;padding:9px 10px;border-radius:10px;background:var(--card-2);display:flex;align-items:center;justify-content:space-between;gap:8px">
          <span style="font-size:8px;color:var(--muted)">目标 ETF 半导体ETF 512480</span>
          <button class="link" data-action="target-etf" style="font-size:8px">查看目标 ETF 持仓 ›</button>
        </div>
      </section>
      <div class="spacer-10"></div>
      <div class="note-banner">${icon("info")}披露持仓存在滞后，仅用于理解基金风格，不构成实时仓位或投资建议。</div>`;
  }

  function estimateContent(fund) {
    return `
      <section class="card chart-card">
        <div class="chart-head">
          <div><h3 style="margin:0;font-size:11.5px">估算分时</h3><p style="margin:4px 0 0;color:var(--muted);font-size:7.5px">${fund.estimateTime} · ${fund.estimateSource} · 估算净值</p></div>
          <button class="table-tool" data-action="refresh">${icon("refresh")}刷新</button>
        </div>
        <div class="chart-readout"><strong class="${tone(fund.estimateRate)}">${fund.estimateValue.toFixed(4)}</strong><span>估算 ${percent(fund.estimateRate)}</span></div>
        ${lineChart([3.05, 3.06, 3.04, 3.09, 3.08, 3.12, 3.11, 3.15, 3.13, 3.16, 3.14, 3.18, 3.16, 3.19, 3.18, 3.2], { height: 210, fill: true, labels: ["09:30", "10:30", "13:00", "15:00"], color: "var(--brand)" })}
        <div class="chart-note">估值仅供参考，可能与最终公布净值存在差异。周末休市时显示最近一次估值。</div>
      </section>
      <div class="spacer-10"></div>
      <div class="card pad">
        <div class="card-title"><div><h3>估算口径</h3><p>当前使用目标 ETF 行情或公开估值接口</p></div><span class="status-pill">已更新</span></div>
        <div class="metric-tiles" style="margin-top:9px">
          <div class="metric-tile"><span>估算净值</span><b>${fund.estimateValue.toFixed(4)}</b><em>${fund.estimateTime}</em></div>
          <div class="metric-tile"><span>估算涨跌</span><b class="${tone(fund.estimateRate)}">${percent(fund.estimateRate)}</b><em>${fund.estimateSource}</em></div>
        </div>
      </div>`;
  }

  function rangeChips(labels, active = 1) {
    return `<div class="chip-row">${labels.map((label, index) => `<button class="mini-chip ${index === active ? "active" : ""}" data-action="range">${label}</button>`).join("")}</div>`;
  }

  function historyContent(fund) {
    return `
      <section class="card chart-card">
        <div class="chart-head"><div><h3 style="margin:0;font-size:11.5px">净值走势</h3><p style="margin:4px 0 0;color:var(--muted);font-size:7.5px">单位净值 · 244 个披露日 · 天天基金</p></div><span class="side" style="font-size:7.5px;color:var(--faint)">刷新</span></div>
        ${rangeChips(["近1月", "近3月", "近6月", "近1年", "近3年", "近5年", "成立以来"], 3)}
        <div class="history-tools"><span class="hint">2026-11-27 · 3.1714</span><select class="select-mini"><option>单位净值</option><option>累计净值</option></select></div>
        ${lineChart([3.0, 3.02, 2.99, 3.04, 3.01, 3.08, 3.12, 3.09, 3.18, 3.22, 3.17, 3.26, 3.31, 3.27, 3.35, 3.32, 3.41, 3.37, 3.44, 3.4, 3.48, 3.46, 3.54, 3.51], { height: 195, labels: ["2025-11", "2026-02", "2026-05", "2026-08", "2026-11"], grid: true })}
        <div class="recent-list">
          <div class="recent-row header"><span>净值日期</span><span>单位净值</span><span>日涨跌</span></div>
          ${[["2026-11-27", "3.1714", "+14.42%", "up"], ["2026-11-26", "2.7716", "+0.05%", "up"], ["2026-11-25", "2.7702", "−1.58%", "down"], ["2026-11-24", "2.8147", "+0.42%", "up"]].map(([day, nav, rate, dir]) => `
            <div class="recent-row"><span>${day}</span><span>${nav}</span><span class="${dir}">${rate}</span></div>`).join("")}
        </div>
      </section>`;
  }

  function returnsContent(fund) {
    return `
      <section class="card chart-card">
        <div class="chart-head"><div><h3 style="margin:0;font-size:11.5px">区间累计收益</h3><p style="margin:4px 0 0;color:var(--muted);font-size:7.5px">按披露的日涨跌复利计算 · 天天基金</p></div><span class="side" style="font-size:7.5px;color:var(--faint)">刷新</span></div>
        ${rangeChips(["近1月", "近3月", "近6月", "近1年", "近3年", "近5年", "成立以来"], 3)}
        <div class="chart-readout"><strong>2026-11-27</strong><span>+14.27%</span></div>
        ${lineChart([0, 2, 1, 4, 3, 7, 6, 9, 8, 12, 11, 15, 13, 17, 14, 18, 16, 20, 19, 16, 14, 17, 13, 14.27], { height: 205, baseline: 0, labels: ["2025-11", "2026-02", "2026-05", "2026-08", "2026-11"], color: "var(--brand)" })}
        <div class="chart-note">图示为区间累计收益，不代表未来表现；不含交易费用和税费。</div>
      </section>`;
  }

  function profileContent(fund) {
    return `
      <div class="profile-cards">
        <section class="card pad">
          <div class="card-title"><div><h3>基金档案</h3><p>数据来自天天基金公开披露</p></div><span class="side">刷新</span></div>
          <div class="profile-grid">
            <div class="profile-item"><span>基金类型</span><b>${fund.kind}</b></div>
            <div class="profile-item"><span>基金公司</span><b>国联安基金</b></div>
            <div class="profile-item"><span>基金经理</span><b>黄欣 · 章椹元</b></div>
            <div class="profile-item"><span>基金规模</span><b>25.40 亿元</b></div>
            <div class="profile-item"><span>申购状态</span><b>开放申购</b></div>
            <div class="profile-item"><span>赎回状态</span><b>开放赎回</b></div>
            <div class="profile-item"><span>累计净值</span><b>3.1714</b></div>
            <div class="profile-item"><span>公布费率</span><b>1.20%</b></div>
          </div>
          <div class="period-grid">
            ${[["近1月", "+14.27%", "430/5842"], ["近3月", "+31.18%", "102/5421"], ["近6月", "+18.66%", "899/5102"], ["近1年", "+63.17%", "51/4622"]].map(([period, rate, rank]) => `
              <div class="period-cell"><span>${period}</span><b class="up">${rate}</b><em>${rank}</em></div>`).join("")}
          </div>
        </section>
        <div class="spacer-10"></div>
        <section class="card pad">
          <div class="card-title"><div><h3>基金经理</h3><p>公开披露，点击展开简介</p></div><span class="side">2 人</span></div>
          <div class="option-list" style="margin-top:4px">
            <div class="option-row" style="align-items:flex-start;padding:8px 0"><span>▾</span><span style="flex:1"><b style="display:block;color:var(--ink);font-size:9px">黄欣 · 2021-03-18 起</b><small style="display:block;margin-top:3px;color:var(--muted);font-size:7.5px;line-height:1.4">偏指数与量化投资，现任多只指数基金基金经理。</small></span></div>
            <div class="option-row" style="align-items:flex-start;padding:8px 0"><span>▸</span><span style="flex:1"><b style="display:block;color:var(--ink);font-size:9px">章椹元 · 2023-05-12 起</b><small style="display:block;margin-top:3px;color:var(--muted);font-size:7.5px">展开查看完整履历。</small></span></div>
          </div>
        </section>
      </div>`;
  }

  function observationContent() {
    return `
      <section class="observation-hero">
        <div class="observation-grade">
          <div><div class="score"><b>88.7</b><span>优先适配</span></div><div class="grade">净值截至 2026-11-27<br>最新净值金叉</div></div>
          <span class="status-pill">MACD 观察</span>
        </div>
        <div class="observation-summary"><span>区间收益 <b class="up">+116.88%</b></span><span>最大回撤 <b>−28.91%</b></span><span>已平仓胜率 <b>47.37%</b></span></div>
        <div class="progress-list">
          ${[["回测超额", 35, 35], ["回撤改善", 25, 25], ["已平仓胜率", 8.6, 20], ["波动空间", 15, 15], ["申购费率", 1, 5]].map(([label, value, max]) => `
            <div class="progress-item"><span>${label}</span><div class="progress-track"><i style="width:${(value / max) * 100}%"></i></div><em>${value} / ${max}</em></div>`).join("")}
        </div>
      </section>
      <div class="spacer-10"></div>
      <section class="card chart-card">
        <div class="chart-head"><div><h3 style="margin:0;font-size:11.5px">净值与 MACD</h3><p style="margin:4px 0 0;color:var(--muted);font-size:7.5px">近 60 日 · 净值 / DIF / DEA / MACD 柱</p></div><span class="side" style="font-size:7.5px">金叉 11-27</span></div>
        ${lineChart([44, 49, 46, 53, 50, 58, 55, 62, 59, 66, 63, 70, 67, 74, 71, 79, 76, 83, 80, 88], { height: 150, color: "var(--brand)" })}
        ${macdChart([10, 14, 12, 18, 16, 22, 19, 26, 22, 29, 25, 33, 30, 37, 34, 41, 38, 44, 40, 46], ["09-01", "09-15", "10-01", "10-15", "11-01"])}
        <div class="chart-note">DIF −0.0541 · DEA −0.0650 · 柱 0.0217 · 仅作研究记录</div>
      </section>
      <div class="spacer-10"></div>
      <div class="metric-tiles">
        ${[["适配形态", "区间整体上移"], ["近一年", "14.27%"], ["年化波动", "50.05%"], ["净值最大回撤", "−51.12%"], ["当前历史位置", "74.7%"], ["趋势拟合 R²", "0.181"], ["效率比 ER(1Y)", "0.018"], ["有效波段", "49 段"]].map(([label, value]) => `<div class="metric-tile"><span>${label}</span><b>${value}</b></div>`).join("")}
      </div>
      <p class="chart-note" style="padding:8px 2px">观察数据由历史净值自动计算，更新至 2026-11-27；后台刷新会继续补齐。</p>`;
  }

  function redObservationContent() {
    return `
      <section class="red-score-card">
        <div class="red-score-top">
          <div><div class="label">综合得分</div><div class="score down">−3<small>分</small></div></div>
          <span class="status-pill">观察区</span>
        </div>
        <div class="score-band"><i style="left:34%"></i></div>
        <div class="score-labels"><span>减仓区 −8~−5</span><span>观察区 −4~−2</span><span>持有区 −1~+1</span><span>定投区 +2~+4</span><span>加仓区 +5~+8</span></div>
        <div class="score-advice">估值偏高，保持观察，暂缓加仓。综合得分由四个锚点相加，分数越低表示越偏贵。</div>
      </section>
      <div class="spacer-10"></div>
      <div class="two-cards">
        <div class="mini-score-card"><label>近一年累计净值位置</label><b>65.1%</b><em>2.6023 → 2.9954，偏高位</em></div>
        <div class="mini-score-card"><label>40 日相对强弱</label><b class="up">+8.99pp</b><em>略强于沪深300，继续观察持续性</em></div>
      </div>
      <div class="spacer-10"></div>
      <section class="card pad">
        <div class="card-title"><div><h3>四锚评分</h3><p>一年分位 · 回撤 · 相对强弱 · 长期分位</p></div><span class="side">−3 分</span></div>
        <div class="progress-list">
          ${[["一年分位锚", 65.1, 100, "−1 分"], ["回撤锚", 4.6, 100, "0 分"], ["相对强弱锚", 59, 100, "−1 分"], ["长期分位锚", 76.3, 100, "−1 分"]].map(([label, value, max, score]) => `
            <div class="progress-item"><span>${label}</span><div class="progress-track"><i style="width:${(value / max) * 100}%"></i></div><em>${score}</em></div>`).join("")}
        </div>
      </section>
      <div class="spacer-10"></div>
      <section class="card chart-card">
        <div class="chart-head"><div><h3 style="margin:0;font-size:11.5px">周线 RSI(14)</h3><p style="margin:4px 0 0;color:var(--muted);font-size:7.5px">2019-01-04 至 2026-12-02 · 本周未完成</p></div><span class="status-pill">54.1 中性区</span></div>
        ${lineChart([52, 58, 54, 61, 57, 49, 55, 62, 58, 47, 51, 56, 60, 55, 44, 52, 57, 61, 54, 50, 55, 58, 52, 54.1], { height: 130, color: "var(--warn)", labels: ["2019", "2021", "2023", "2026"] })}
        <div class="chart-note">绿点 40 附近布局参考 · 红点 70 附近止盈参考 · 40/70 仅为观察阈值</div>
      </section>
      <div class="spacer-10"></div>
      <div class="metric-tiles">
        ${[["策略年化", "7.6%"], ["躺平年化", "5.9%"], ["最大回撤", "−16.9%"], ["已平仓", "2 轮 · 胜率 100%"], ["当前状态", "持有 · 68% 时间"], ["对应红利指数", "中证红利 H30269"]].map(([label, value]) => `<div class="metric-tile"><span>${label}</span><b>${value}</b></div>`).join("")}
      </div>
      <p class="chart-note" style="padding:8px 2px">RSI 为价格指数回测，不含分红、费用和税费；观察结果不构成买卖建议。</p>`;
  }

  function newsContent() {
    return `
      <div class="news-move">
        <div><span>盘中估算</span><strong class="up">+14.42%</strong><span>16:04 · 涨幅较大</span></div>
        <p>波动偏大：近期资讯里 2/3 条属于价格或业绩面，更可能与本次涨跌相关。请结合公告和基金净值核对。</p>
      </div>
      <div class="spacer-10"></div>
      <section class="card pad">
        <div class="card-title"><div><h3>主题新闻</h3><p>半导体主题 · 按发布时间倒序 · 东方财富资讯</p></div><span class="side">刷新</span></div>
        ${[
          ["半导体设备订单回暖，国产替代链持续活跃", "多家设备厂商披露订单改善，市场关注先进制程扩产节奏。", "价格", "东方财富", "12-08 16:32"],
          ["多家上市公司发布业绩预告，存储芯片景气度回升", "存储价格环比改善，产业链公司对明年需求保持乐观。", "业绩", "证券时报", "12-08 14:05"],
          ["机构：关注国产算力与先进封装投资机会", "机构观点认为算力基础设施建设仍处于高投入阶段。", "机构", "财联社", "12-08 11:20"],
          ["政策端持续支持集成电路产业发展", "相关部门发布产业支持举措，强调关键环节自主可控。", "政策", "上海证券报", "12-07 09:40"]
        ].map(([title, summary, tag, source, time]) => `
          <article class="news-item">
            <h3 class="news-title">${title}</h3>
            <p class="news-summary">${summary}</p>
            <div class="news-meta"><span>${source}</span><time>${time}</time><em class="news-tag">${tag}</em><span style="margin-left:auto;color:var(--brand)">原文 ↗</span></div>
          </article>`).join("")}
      </section>
      <div class="spacer-10"></div>
      <div class="info-banner">${icon("info")}主题新闻用于解释消息面，不代表平台立场；点击原文将离开基金看板。</div>`;
  }

  function detailFund(defaultCode = "007300") {
    return FUNDS.find((item) => item.code === state.detailFundCode)
      || FUNDS.find((item) => item.code === defaultCode)
      || FUNDS[0];
  }

  function detailHoldingsScreen() {
    const fund = detailFund();
    return detailApp(fund, "holdings", holdingsContent(fund));
  }

  function detailEstimateScreen() {
    const fund = detailFund();
    return detailApp(fund, "estimate", estimateContent(fund));
  }

  function detailHistoryScreen() {
    const fund = detailFund();
    return detailApp(fund, "history", historyContent(fund));
  }

  function detailReturnsScreen() {
    const fund = detailFund();
    return detailApp(fund, "returns", returnsContent(fund));
  }

  function detailProfileScreen() {
    const fund = detailFund();
    return detailApp(fund, "profile", profileContent(fund));
  }

  function detailObservationScreen() {
    const fund = detailFund();
    const content = fund.groups.includes("red") && !fund.groups.includes("macd")
      ? redObservationContent()
      : observationContent();
    return detailApp(fund, "observation", content, {
      cta: false
    });
  }

  function detailRedScreen() {
    const fund = FUNDS.find((item) => item.code === "090010");
    return detailApp(fund, "observation", redObservationContent(), { cta: false });
  }

  function detailNewsScreen() {
    const fund = detailFund();
    return detailApp(fund, "news", newsContent(), { cta: false });
  }

  function holdingEditScreen() {
    const fund = detailFund();
    const sheet = `
      <div class="sheet-backdrop" data-close-sheet="1">
        <section class="bottom-sheet" style="max-height:73%" role="dialog" aria-modal="true" aria-label="编辑持仓">
          <div class="sheet-handle"></div>
          <div class="sheet-head">
            <div><h2>编辑持仓</h2><p>${fund.name} · 只保存在这台设备</p></div>
            <button class="sheet-close" data-close-sheet="1" aria-label="关闭">${icon("close")}</button>
          </div>
          <div class="form-card card">
            <div class="form-row"><label>持有份额</label><span class="input">${money(fund.shares)} <small>份</small></span></div>
            <div class="form-row"><label>单位成本</label><span class="input">${fund.cost.toFixed(4)} <small>元</small></span></div>
            <div class="form-row"><label>当前最新净值</label><span class="input">${fund.nav.toFixed(4)} <small>元</small></span></div>
            <div class="form-row"><label>持仓金额预估</label><span class="input" style="color:var(--brand)">¥${money(fund.value)}</span></div>
            <div class="form-row"><label>持有收益预估</label><span class="input ${tone(fund.profit)}">${signed(fund.profit)}</span></div>
          </div>
          <p class="chart-note" style="padding:8px 2px">留空份额并保存会清除本地持仓。单位成本仅用于收益计算，不改变基金净值。</p>
          <div class="note-banner">${icon("info")}PC 端单位成本只显示 4 位小数，实际计算保留更多位数，持有收益可能略有差异。</div>
          <div style="display:flex;gap:8px;margin-top:12px"><button class="btn ghost" style="flex:1" data-close-sheet="1">取消</button><button class="btn primary" style="flex:1" data-close-sheet="1">保存持仓</button></div>
        </section>
      </div>`;
    return detailApp(fund, "holdings", holdingsContent(fund), { overlay: sheet, cta: false });
  }

  function stockDetailScreen() {
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:28px">
        ${backNav("股票走势", { subtitle: "长鑫科技 · 688825 · 基金重仓股", parent: "detail-holdings", actions: iconButton("share", { action: "share" }) })}
        <div class="pad">
          <section class="card stock-hero">
            <div class="price"><b>48.26 元</b><span class="up">+5.33%</span></div>
            <p class="chart-note">2026-11-27 · 前复权日线 · 腾讯行情</p>
            ${rangeChips(["近1月", "近3月", "近6月", "近1年", "近3年", "近5年", "全部"], 1)}
            ${lineChart([40, 42, 39, 43, 41, 45, 43, 47, 45, 49, 46, 50, 48, 51, 49, 52, 50, 53, 51, 54], { height: 210, fill: true, labels: ["09-01", "09-15", "10-01", "10-15", "11-01"], color: "var(--brand)" })}
          </section>
          <div class="spacer-10"></div>
          <div class="info-banner">${icon("info")}股票走势只用于理解基金披露持仓的当日表现，不构成个股建议。</div>
        </div>
      </div>`);
  }

  const MARKET_CATEGORIES = [
    ["overview", "大盘资金"],
    ["industry", "行业板块"],
    ["style", "风格板块"],
    ["concept", "概念板块"],
    ["region", "地域板块"]
  ];

  function marketCategoryChips(active) {
    return `
      <div class="filter-row" role="tablist" aria-label="行情分类">
        ${MARKET_CATEGORIES.map(([id, label]) => `
          <button class="filter-chip ${active === id ? "active" : ""}" data-market-category="${id}">${label}</button>`).join("")}
      </div>`;
  }

  function marketIndexGrid() {
    return `
      <div class="market-grid">
        ${INDICES.map((item, index) => `
          <button class="market-index-tile" data-nav="market-index" data-index="${index}">
            <div class="top"><span class="name">${item.name}</span><span class="code">${item.code}</span></div>
            <div class="value ${item.rate.startsWith("+") ? "up" : "down"}">${item.value}</div>
            <div class="change ${item.rate.startsWith("+") ? "up" : "down"}"><span>${item.rate}</span> <span style="float:right">${item.change}</span></div>
            ${sparkline([42, 45, 43, 48, 46, 52, 49, 55, 53, 58, 55, 61, 58, 64], item.rate.startsWith("+") ? "var(--up)" : "var(--down)", { width: 100, height: 18 })}
          </button>`).join("")}
      </div>`;
  }

  function marketOverviewContent() {
    return `
      ${marketIndexGrid()}
      <div class="spacer-12"></div>
      <section class="card pad">
        <div class="card-title"><div><h3>沪深两市</h3><p>成交额 · 11-30 11:58 · 东方财富</p></div><span class="side">获取于 11:59</span></div>
        <div class="stat-grid" style="margin-top:10px">
          <div class="stat-cell"><span>成交额</span><b>14,761.03 亿</b></div>
          <div class="stat-cell"><span>上涨</span><b class="up">4,473</b></div>
          <div class="stat-cell"><span>平盘</span><b>140</b></div>
          <div class="stat-cell"><span>下跌</span><b class="down">685</b></div>
        </div>
      </section>
      <div class="spacer-10"></div>
      <section class="card pad">
        <div class="card-title"><div><h3>两市资金流向</h3><p>分时 · 主力净流入 · 东方财富</p></div><span class="side">获取于 11:59</span></div>
        <div class="flow-grid" style="margin-top:9px">
          ${[["主力", "+202.94 亿", "on"], ["超大单", "+131.06 亿"], ["大单", "+71.88 亿"], ["中单", "−75.91 亿"], ["小单", "−127.03 亿"]].map(([label, amount, cls]) => `
            <div class="flow-pill ${cls}"><span>${label}</span><b class="${amount.startsWith("+") ? "up" : "down"}">${amount}</b></div>`).join("")}
        </div>
        ${lineChart([40, 58, 35, 48, 28, 45, 22, 36, 30, 48, 42, 62, 55, 78, 68, 94, 84, 112, 101, 126, 118, 145, 132, 155], { height: 190, fill: true, labels: ["09:30", "10:30", "13:00", "14:00", "15:00"], color: "var(--brand)" })}
        <div class="chart-note">主力净流入 +202.94 亿元，备用源只提供主力口径时会明确标注。</div>
      </section>
      <div class="spacer-10"></div>
      <section class="card pad">
        <div class="card-title"><div><h3>领涨板块</h3><p>今日 · 行业板块 · 主力净流入</p></div><button class="link" data-market-category="industry">完整排行 ›</button></div>
        <div class="sector-list">
          ${SECTORS.slice(0, 5).map((sector, index) => `
            <div class="sector-row"><span class="sector-rank">${index + 1}</span><span class="sector-name">${sector.name}</span><span class="sector-track"><i class="${sector.down ? "down" : "up"}" style="width:${sector.range}%"></i></span><strong class="${sector.down ? "down" : "up"}">${sector.amount}</strong></div>`).join("")}
        </div>
      </section>`;
  }

  function marketSectorContent(category = "industry") {
    const label = MARKET_CATEGORIES.find(([id]) => id === category)?.[1] ?? "行业板块";
    return `
      <div class="segmented" style="margin-bottom:10px">
        <button class="active">今日</button><button>近 5 日</button><button>近 10 日</button>
      </div>
      <section class="card pad">
        <div class="card-title"><div><h3>${label}资金排行</h3><p>24 个板块 · 主力净流入（亿元） · 行情时间由数据源提供</p></div><span class="side">获取于 11:59</span></div>
        <div class="sector-list" style="margin-top:8px">
          ${[...SECTORS, ...SECTORS].map((sector, index) => ({
            ...sector,
            name: index > 7 ? `${sector.name}Ⅱ` : sector.name,
            range: Math.max(11, sector.range - (index % 4) * 9)
          })).slice(0, 18).map((sector, index) => `
            <div class="sector-row"><span class="sector-rank">${index + 1}</span><span class="sector-name">${sector.name}</span><span class="sector-track"><i class="${sector.down ? "down" : "up"}" style="width:${sector.range}%"></i></span><strong class="${sector.down ? "down" : "up"}">${sector.amount}</strong></div>`).join("")}
        </div>
      </section>
      <div class="spacer-10"></div>
      <div class="info-banner">${icon("info")}板块排行按主力净流入展示；切换周期会重新拉取数据，刷新失败时保留上次结果。</div>`;
  }

  function marketContent(category = "overview") {
    return category === "overview" ? marketOverviewContent() : marketSectorContent(category);
  }

  function marketScreen() {
    const category = state.marketCategory || "overview";
    return appShell(`
      <div class="scroll-area with-tabs">
        ${topBar("行情中心", "11 月 30 日 · 北京时间", iconButton("refresh", { action: "refresh", label: "刷新" }))}
        ${marketCategoryChips(category)}
        <div class="pad">${marketContent(category)}</div>
      </div>`, { activeTab: "market", root: true });
  }

  const marketIndex = () => INDICES[state.marketIndex || 0];

  function marketIndexScreen() {
    const item = marketIndex();
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:28px">
        ${backNav(item.name, { subtitle: `${item.code} · 北京时间`, parent: "market", actions: iconButton("share", { action: "share" }) })}
        <div class="pad">
          <section class="card chart-card">
            <div class="chart-head"><div><h3 style="margin:0;font-size:11.5px">${item.name}走势</h3><p style="margin:4px 0 0;color:var(--muted);font-size:7.5px">${item.stamp} · 东方财富 · 指数点位</p></div><span class="side" style="font-size:7.5px">刷新</span></div>
            ${rangeChips(["分时", "近1月", "近3月", "近半年", "近1年", "近3年", "近5年"], 0)}
            <div class="chart-readout"><strong class="${item.rate.startsWith("+") ? "up" : "down"}">${item.value}</strong><span>${item.rate} · ${item.change}</span></div>
            ${lineChart([52, 54, 51, 56, 53, 59, 56, 63, 60, 67, 64, 72, 68, 74, 71, 78, 75, 82, 78, 84], { height: 220, fill: true, labels: ["09:30", "10:30", "13:00", "14:00", "15:00"], color: item.rate.startsWith("+") ? "var(--up)" : "var(--down)" })}
            <div class="chart-note">${item.name} · 分时走势 · 数据可能延迟</div>
          </section>
          <div class="spacer-10"></div>
          <div class="metric-tiles">
            <div class="metric-tile"><span>今开</span><b>3,547.20</b></div>
            <div class="metric-tile"><span>昨收</span><b>3,476.88</b></div>
            <div class="metric-tile"><span>最高</span><b>3,612.50</b></div>
            <div class="metric-tile"><span>最低</span><b>3,533.11</b></div>
          </div>
          <div class="spacer-10"></div>
          <div class="info-banner">${icon("info")}指数历史走势和分时共用同一页，返回仍会回到行情中心原来的分类。</div>
        </div>
      </div>`);
  }

  function futuresAddSheet() {
    return `
      <div class="sheet-backdrop" data-close-sheet="1">
        <section class="bottom-sheet" role="dialog" aria-modal="true" aria-label="添加期货品种">
          <div class="sheet-handle"></div>
          <div class="sheet-head">
            <div><h2>添加品种</h2><p>搜索外盘期货、指数或商品品种</p></div>
            <button class="sheet-close" data-close-sheet="1">${icon("close")}</button>
          </div>
          <label class="search-box">${icon("search")}<input placeholder="输入名称或品种代码"></label>
          <div style="margin-top:10px">
            ${[["NQ", "纳斯达克100期货", "NQ · CME"], ["FDAX", "德国 DAX 期货", "FDAX · EUREX"], ["NK", "日经 225 期货", "NK · CME"]].map(([code, name, meta]) => `
              <div class="search-result"><span class="search-logo">${code.slice(0, 1)}</span><div class="search-info"><b>${name}</b><span>${code} · ${meta}</span></div><span class="search-action">添加</span></div>`).join("")}
          </div>
        </section>
      </div>`;
  }

  function futuresScreen() {
    return appShell(`
      <div class="scroll-area with-tabs">
        ${topBar("期货", "新浪财经 · 报价可能延迟 · 北京时间", `
          ${iconButton("plus", { variant: "primary", action: "add-futures", label: "添加品种" })}
        `)}
        <div class="filter-row">
          <button class="filter-chip active">外盘行情 <b>9</b></button>
          <button class="filter-chip" data-action="sort-futures">默认顺序 ${icon("sort")}</button>
          <button class="filter-chip" data-action="refresh">5 秒刷新</button>
        </div>
        <div class="pad">
          <div class="section-head"><h3>外盘主力 <span>9 个品种</span></h3><span class="link">6 涨 3 跌</span></div>
          <div class="futures-list">
            ${FUTURES.map((item, index) => `
              <button class="futures-row" data-nav="futures-detail" data-futures="${index}">
                <span class="grip">${icon("grip")}</span>
                <span class="futures-name"><b>${item.name}</b><span>${item.meta}</span></span>
                ${sparkline(item.points, item.dir === "up" ? "var(--up)" : "var(--down)", { width: 58, height: 20 })}
                <span class="futures-price"><b>${item.price}</b><span class="${item.dir}">${item.rate}</span></span>
                <span class="futures-time">${item.time}</span>
              </button>`).join("")}
          </div>
          <p class="table-note">${icon("info")}长按拖动调整顺序；切到涨跌幅排序时顺序只影响当前展示。</p>
          <div style="height:8px"></div>
          <div class="note-banner">${icon("info")}报价可能延迟，休市/停盘状态不沿用涨跌颜色误导。</div>
        </div>
      </div>
      ${state.futuresAddOpen ? futuresAddSheet() : ""}`, { activeTab: "futures", root: true });
  }

  function futuresDetailScreen() {
    const item = FUTURES[state.futuresIndex || 0];
    const price = Number(item.price.replaceAll(",", ""));
    const stats = item.symbol === "VX"
      ? [["今开", "24.80"], ["最高", "25.12"], ["最低", "22.71"], ["参考价", "25.02"], ["振幅", "9.63%"], ["持仓量", "238,410"]]
      : [
          ["今开", money(price * .987, 2)],
          ["最高", money(price * 1.012, 2)],
          ["最低", money(price * .981, 2)],
          ["参考价", money(price * .996, 2)],
          ["振幅", "3.1%"],
          ["持仓量", "386,204"]
        ];
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:28px">
        ${backNav(item.name, { subtitle: `${item.symbol} · ${item.meta.split(" · ")[1] || "CFD"} · 北京时间`, parent: "futures", actions: iconButton("share", { action: "share" }) })}
        <div class="pad">
          <section class="detail-hero-dark">
            <div class="futures-quote-line"><strong class="${item.dir}">${item.price}</strong><span class="${item.dir}">${item.rate}</span><span class="faint">报价 ${item.time}</span></div>
            <div class="futures-stats">
              ${stats.map(([label, value]) => `<div><span>${label}</span><b>${value}</b></div>`).join("")}
            </div>
          </section>
          <div class="spacer-10"></div>
          <div class="segmented">
            ${["分时", "五日", "日K", "周K", "月K"].map((label) => `<button class="${label === (state.futuresTab || "分时") ? "active" : ""}" data-futures-tab="${label}">${label}</button>`).join("")}
          </div>
          <div class="spacer-8"></div>
          <section class="card chart-card">
            <div class="chart-head"><div><h3 style="margin:0;font-size:11.5px">${state.futuresTab || "分时"}走势</h3><p style="margin:4px 0 0;color:var(--muted);font-size:7.5px">${item.meta} · 最新 ${item.price} · ${item.rate}</p></div><span class="side" style="font-size:7.5px">刷新</span></div>
            ${(state.futuresTab || "分时") === "分时"
              ? lineChart(item.points, { height: 205, labels: ["07:00", "12:00", "18:00", "02:00"], color: item.dir === "up" ? "var(--up)" : "var(--down)" })
              : candleChart()}
            <div class="chart-note">${(state.futuresTab || "分时") === "分时" ? "分时 MACD 在超过 35 个点时显示；横轴为北京时间。" : "K 线仅展示价格走势，暂不叠加成交量和持仓量。"}</div>
          </section>
          <div class="spacer-10"></div>
          <div class="info-banner">${icon("info")}期货报价来自新浪财经公开接口，可能延迟；仅供学习和研究。</div>
        </div>
      </div>`);
  }

  function settingsRow(iconName, title, subtitle, { nav = "", action = "", value = "" } = {}) {
    return `
      <button class="settings-row" ${nav ? `data-nav="${nav}"` : `data-action="${action}"`}>
        <span class="settings-icon">${icon(iconName)}</span>
        <span class="settings-text"><b>${title}</b><span>${subtitle}</span></span>
        ${value ? `<span class="settings-value">${value}</span>` : ""}
        ${icon("chevron-right", "settings-chevron")}
      </button>`;
  }

  function meScreen() {
    return appShell(`
      <div class="scroll-area with-tabs">
        ${topBar("我的", "数据只保存在这台设备", iconButton("info", { nav: "update", label: "关于" }))}
        <div class="pad">
          <section class="me-brand">
            <span class="brand-icon">${icon("trend")}</span>
            <div><h2>基金看板</h2><p>FundDesk · 无账号、无遥测、无服务端</p></div>
            <span class="version">1.1.0</span>
          </section>
          <div class="spacer-12"></div>
          <div class="section-head"><h3>我的数据</h3><button class="link" data-nav="data-backup">管理</button></div>
          <div class="data-stats">
            <div class="data-stat"><b>8</b><span>自选基金</span></div>
            <div class="data-stat"><b>8</b><span>持有</span></div>
            <div class="data-stat"><b>2</b><span>观察组</span></div>
            <div class="data-stat"><b>1.2 MB</b><span>占用空间</span></div>
          </div>
          <div style="display:flex;gap:8px;margin-top:8px">
            <button class="btn ghost" style="flex:1" data-nav="data-backup">${icon("download")}导出备份</button>
            <button class="btn ghost" style="flex:1" data-nav="import-holdings">${icon("upload")}导入持仓</button>
          </div>
          <div class="spacer-14"></div>
          <div class="settings-group">
            ${settingsRow("theme", "外观与刷新", "跟随系统 / 浅色 / 深色 · 10 秒", { nav: "settings" })}
            ${settingsRow("database", "数据与备份", "完整 v4、持仓 TSV、恢复点", { nav: "data-backup" })}
            ${settingsRow("widget", "桌面小组件", "上证、收益率、当日收益", { nav: "widget" })}
            ${settingsRow("book", "使用指南", "三步导入与日常口径", { nav: "usage-guide" })}
          </div>
          <div class="spacer-12"></div>
          <div class="settings-group">
            ${settingsRow("chat", "加入社群", "QQ 群与微信", { nav: "community" })}
            ${settingsRow("heart", "支持开发", "自愿赞赏，不解锁功能", { nav: "support" })}
            ${settingsRow("update", "关于与更新", "1.1.0 · 检查更新", { nav: "update" })}
            ${settingsRow("shield", "免责声明", "数据来源、风险与许可", { nav: "disclaimer" })}
          </div>
          <p class="chart-note" style="text-align:center;padding:16px 8px 7px">行情来自公开接口 · 仅供学习研究</p>
        </div>
      </div>`, { activeTab: "me", root: true });
  }

  function settingsScreen() {
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:28px">
        ${backNav("外观与刷新", { subtitle: "主题、自动检查与请求保护", parent: "me" })}
        <div class="pad">
          <section class="card pad">
            <div class="card-title"><div><h3>外观主题</h3><p>手动切换；跟随系统会随 Android 深色模式变化</p></div><span class="settings-icon">${icon("theme")}</span></div>
            <div class="radio-row" style="margin-top:12px">
              <button class="${state.theme === "light" ? "active" : ""}" data-set-theme="light">浅色</button>
              <button class="${state.theme === "dark" ? "active" : ""}" data-set-theme="dark">深色</button>
              <button data-set-theme="system">跟随系统</button>
            </div>
          </section>
          <div class="spacer-10"></div>
          <section class="card pad">
            <div class="card-title"><div><h3>自动刷新间隔</h3><p>前台可见时自动检查自选基金、指数、行情和期货</p></div><span class="settings-icon">${icon("timer")}</span></div>
            <div class="radio-row" style="margin-top:12px">
              ${[5, 10, 30, 60].map((second) => `<button class="${second === 10 ? "active" : ""}" data-refresh-interval="${second}">${second} 秒</button>`).join("")}
            </div>
            <div class="info-banner" style="margin-top:12px">${icon("info")}当前每 10 秒自动检查。回到前台补一次；进入后台暂停。</div>
          </section>
          <div class="spacer-10"></div>
          <section class="card pad">
            <div class="card-title"><div><h3>刷新口径</h3><p>与桌面保持同一套请求保护</p></div></div>
            <div class="option-list" style="margin-top:4px">
              <div class="option-row"><span>盘中估算</span><span style="margin-left:auto;color:var(--ink)">每 10 秒检查</span></div>
              <div class="option-row"><span>最新净值</span><span style="margin-left:auto;color:var(--ink)">沿用缓存周期</span></div>
              <div class="option-row"><span>请求保护</span><span style="margin-left:auto;color:var(--ink)">去重 + 退避</span></div>
              <div class="option-row"><span>后台刷新</span><span style="margin-left:auto;color:var(--muted)">首版不承诺</span></div>
            </div>
          </section>
        </div>
      </div>`);
  }

  function dataBackupScreen() {
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:100px">
        ${backNav("数据与备份", { subtitle: "完整 v4 · 便携 v3 · 本地恢复点", parent: "me", actions: iconButton("share", { action: "share" }) })}
        <div class="pad">
          <section class="me-brand">
            <span class="brand-icon">${icon("database")}</span>
            <div><h2>本机数据</h2><p>最后保存 11-29 23:12 · board.json + board.backup.json</p></div>
            <span class="version">1.2 MB</span>
          </section>
          <div class="spacer-12"></div>
          <div class="settings-group">
            ${settingsRow("download", "导出完整备份", "自选、持仓、分组、设置和快照", { action: "export-full", value: "v4" })}
            ${settingsRow("file", "导出备份持仓", "可重新导入的 TSV 文件", { action: "export-holdings", value: "8 只" })}
            ${settingsRow("upload", "导入看板备份", "先预览，再覆盖当前看板", { action: "import-board" })}
            ${settingsRow("file", "批量导入持仓", "AI 模板、文件、粘贴文本", { nav: "import-holdings" })}
          </div>
          <div class="spacer-12"></div>
          <div class="section-head"><h3>自动恢复点 <span>最近 3 个</span></h3><span class="link">说明</span></div>
          <div class="settings-group">
            ${[["今天 23:12", "8 只基金 · 完整设置"], ["12-08 18:42", "8 只基金 · 完整设置"], ["12-07 09:05", "7 只基金 · 完整设置"]].map(([time, meta]) => `
              <button class="settings-row" data-action="restore-point">
                <span class="settings-icon">${icon("clock")}</span>
                <span class="settings-text"><b>${time}</b><span>${meta}</span></span>
                <span class="settings-value">恢复</span>
              </button>`).join("")}
          </div>
          <div class="spacer-12"></div>
          <div class="note-banner">${icon("shield")}导入或恢复前会自动生成恢复点；确认时若数据已变化，会重新预览再写入。</div>
        </div>
      </div>`);
  }

  function backupPreviewScreen() {
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:110px">
        ${backNav("恢复备份预览", { subtitle: "完整备份 v4 · 已通过格式校验", parent: "data-backup" })}
        <div class="pad">
          <div class="info-banner">${icon("check")}备份读取成功，尚未写入。确认后会替换当前看板和持仓，先自动创建恢复点。</div>
          <div class="spacer-10"></div>
          <section class="card pad">
            <div class="card-title"><div><h3>基金看板-完整备份-2026-12-08.json</h3><p>来自桌面端 · 完整备份 v4</p></div><span class="status-pill">v4</span></div>
            <div class="profile-grid" style="margin-top:11px">
              <div class="profile-item"><span>基金数量</span><b>8 只</b></div>
              <div class="profile-item"><span>当前看板</span><b>8 只</b></div>
              <div class="profile-item"><span>看板设置</span><b>将覆盖</b></div>
              <div class="profile-item"><span>基金快照</span><b>将恢复</b></div>
              <div class="profile-item"><span>观察数据</span><b>随备份恢复</b></div>
              <div class="profile-item"><span>备份时间</span><b>12-08 17:23</b></div>
            </div>
          </section>
          <div class="spacer-10"></div>
          <section class="card pad">
            <div class="card-title"><div><h3>替换范围</h3><p>完整备份会替换当前持仓与分组</p></div></div>
            <div class="option-list" style="margin-top:4px">
              <div class="option-row"><span>自选基金</span><span style="margin-left:auto;color:var(--ink)">8 只 → 8 只</span></div>
              <div class="option-row"><span>持仓与成本</span><span style="margin-left:auto;color:var(--ink)">全部替换</span></div>
              <div class="option-row"><span>分组</span><span style="margin-left:auto;color:var(--ink)">全部替换</span></div>
              <div class="option-row"><span>外观与刷新</span><span style="margin-left:auto;color:var(--ink)">按备份覆盖</span></div>
            </div>
          </section>
          <div class="spacer-10"></div>
          <div class="note-banner">${icon("shield")}确认时若备份文件或当前数据发生变化，会重新校验；写入失败则保留原看板。</div>
        </div>
      </div>
      <div class="bottom-cta"><button class="btn ghost" data-nav="data-backup">取消</button><button class="btn primary" data-action="confirm-restore">${icon("upload")}确认恢复</button></div>`);
  }

  function importHoldingsScreen() {
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:100px">
        ${backNav("批量导入持仓", { subtitle: "从支付宝、天天基金持仓截图生成表格", parent: "data-backup" })}
        <div class="pad">
          <div class="info-banner">${icon("info")}先截取持仓详情，把截图和模板提示词发给豆包等 AI；导入前核对六位代码、份额和每份成本。</div>
          <div class="spacer-10"></div>
          <div class="settings-group">
            ${settingsRow("download", "保存 AI 导入模板", "TXT · 可分享到 AI 工具", { action: "template" })}
            ${settingsRow("upload", "导入持仓文件", "TSV / TXT · Android 系统文件选择", { action: "choose-import-file" })}
            ${settingsRow("file", "粘贴持仓文本", "在下方输入或粘贴表格", { action: "focus-import" })}
          </div>
          <div class="spacer-10"></div>
          <section class="card form-card">
            <h3>持仓表格文本</h3>
            <textarea style="width:100%;height:108px;resize:none;border:1px solid var(--line);border-radius:10px;background:var(--card-2);color:var(--ink);padding:9px;font:9px/1.55 ui-monospace,SFMono-Regular,Menlo,monospace" spellcheck="false">基金代码	基金名称	持有份额	每份成本
007300	国联安中证半导体ETF联接A	6000.00	2.5000
090010	大成中证红利指数A	10000.00	2.8000</textarea>
            <div style="display:flex;gap:8px;margin-top:8px"><button class="btn ghost" style="flex:1" data-action="focus-import">粘贴</button><button class="btn primary" style="flex:1" data-nav="import-preview">预览持仓</button></div>
          </section>
          <div class="spacer-10"></div>
          <p class="chart-note">已有基金默认只补齐空白字段；需要更新已有份额或成本时，可在预览后勾选覆盖。</p>
        </div>
      </div>`);
  }

  function importPreviewScreen() {
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:100px">
        ${backNav("导入预览", { subtitle: "2 只基金 · 1 只新增，1 只已有", parent: "import-holdings" })}
        <div class="pad">
          <div class="info-banner">${icon("check")}格式检查通过。请对照截图核对代码、份额和每份成本；空白字段会跳过。</div>
          <div class="spacer-10"></div>
          <section class="settings-group">
            ${[
              ["007300", "国联安中证半导体ETF联接A", "新增", "6,000.00", "2.5000", "—", "—"],
              ["090010", "大成中证红利指数A", "已有", "10,000.00", "2.8000", "10,000.00", "2.8000"]
            ].map(([code, name, stateLabel, shares, cost, oldShares, oldCost]) => `
              <div class="settings-row" style="align-items:flex-start;padding-top:11px;padding-bottom:11px">
                <span class="settings-icon">${icon("file")}</span>
                <span class="settings-text" style="white-space:normal"><b>${code} · ${name}</b><span style="margin-top:5px">导入：${shares} 份 · ¥${cost} / 份</span><span style="margin-top:3px">当前：${oldShares} 份 · ${oldCost === "—" ? "无成本" : `¥${oldCost} / 份`}</span></span>
                <span class="status-pill" style="${stateLabel === "新增" ? "background:var(--brand-soft);color:var(--brand)" : ""}">${stateLabel}</span>
              </div>`).join("")}
          </section>
          <div class="spacer-10"></div>
          <label class="transfer-checkbox" style="display:flex;align-items:center;gap:8px;font-size:9px;color:var(--muted)"><span class="check on" style="display:grid;place-items:center;width:17px;height:17px;border-radius:5px;background:var(--brand);color:#fff">✓</span>用表格中已填写的份额和成本覆盖同代码基金</label>
          <p class="chart-note" style="padding-top:7px">默认只补齐空白字段；同一基金分布在多个平台时，请先核实合计持仓。</p>
          <div class="spacer-12"></div>
          <button class="btn primary block" data-action="complete-import">确认导入持仓</button>
          <button class="btn ghost block" style="margin-top:8px" data-nav="import-holdings">返回修改</button>
        </div>
      </div>`);
  }

  function redIndexScreen() {
    const currentIndex = RED_INDICES.find((item) => item.code === state.redIndex) || RED_INDICES[0];
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:100px">
        ${backNav("红利指数估值", { subtitle: "截至 2026-12-02 · 10Y 国债 1.86% · 中证指数", parent: "board-red", actions: iconButton("share", { action: "poster" }) })}
        <div class="pad">
          <div class="segmented blue"><button class="active">四指数排名</button><button data-nav="board-red">红利基金</button></div>
          <div class="spacer-10"></div>
          <section class="card pad">
            <div class="card-title"><div><h3>温度排名</h3><p>按温度从低到高 · 越低越接近布局区</p></div><span class="side">4 只指数</span></div>
            ${RED_INDICES.map((index) => `
              <div class="red-index-rank ${index.code === currentIndex.code ? "current" : ""}" data-red-index="${index.code}" role="button" tabindex="0">
                <span class="pos">${index.pos}</span>
                <span class="name"><b>${index.name}</b><span>${index.code}</span></span>
                <span class="temp-track"><i style="width:${index.temperature}%"></i></span>
                <span class="temp">${index.temperature.toFixed(1)}</span>
              </div>`).join("")}
          </section>
          <div class="spacer-10"></div>
          <div class="matrix-wrap card" style="padding:7px 0">
            <table class="red-matrix">
              <thead><tr><th>指数</th><th>温度</th><th>RSI</th><th>PE</th><th>PE 10年</th><th>PB</th><th>股息率</th><th>股债利差</th><th>52周</th></tr></thead>
              <tbody>${RED_INDICES.map((index) => `
                <tr><td class="idx-name">${index.name}<em>${index.code}</em></td><td><b>${index.temperature.toFixed(1)}</b></td><td><b>${index.rsi}</b></td><td>${index.pe.toFixed(2)}</td><td>${index.pe10}</td><td>${index.pb == null ? "—" : index.pb.toFixed(2)}</td><td>${index.yield}</td><td>${index.spread}</td><td class="${index.ret52.startsWith("−") ? "down" : "up"}">${index.ret52}</td></tr>`).join("")}</tbody>
            </table>
          </div>
          <p class="table-note">${icon("info")}左右滑动查看 PB、股息率、股债利差和 52 周涨幅；RSI 带 * 表示本周未完成。</p>
          <div class="spacer-10"></div>
          <section class="red-score-card">
            <div class="red-score-top"><div><div class="label">${currentIndex.name} · ${currentIndex.code}</div><div class="score">${currentIndex.temperature.toFixed(1)}<small>°</small></div></div><span class="status-pill">${currentIndex.temperature < 60 ? "中性 · 观察" : "偏高 · 关注"}</span></div>
            <div class="score-band"><i style="left:${currentIndex.temperature}%"></i></div>
            <div class="score-labels"><span>低温</span><span>偏冷</span><span>中性</span><span>偏热</span><span>高温</span></div>
            <div class="score-advice">PE ${currentIndex.pe.toFixed(2)} · 10 年分位 ${currentIndex.pe10} · 股息率 ${currentIndex.yield} · 股债利差 ${currentIndex.spread}。温度${currentIndex.temperature < 60 ? "仍在中性区" : "偏高"}，保持观察。</div>
          </section>
          <div class="spacer-10"></div>
          <section class="card chart-card">
            <div class="chart-head"><div><h3 style="margin:0;font-size:11.5px">周线 RSI(14)</h3><p style="margin:4px 0 0;color:var(--muted);font-size:7.5px">本周未完成 · ${currentIndex.rsi} · 中性区</p></div><span class="status-pill">40 / 70 参考</span></div>
            ${lineChart([51, 57, 54, 61, 58, 48, 54, 60, 56, 46, 52, 58, 62, 55, 43, 50, 56, 60, 53, 48, 54, 58, 51, 54.1], { height: 140, color: "var(--warn)", labels: ["2019", "2021", "2023", "2026"] })}
            <div class="chart-note">绿点 40 附近布局参考 · 红点 70 附近止盈参考 · 回测为价格指数口径，不含分红、费用和税费。</div>
          </section>
          <div class="spacer-10"></div>
          <div class="two-cards">
            <div class="mini-score-card"><label>策略年化</label><b class="up">7.6%</b><em>躺平 5.9% · 最大回撤 −16.9%</em></div>
            <div class="mini-score-card"><label>已平仓</label><b>2 轮</b><em>胜率 100% · 当前持有 68% 时间</em></div>
          </div>
        </div>
      </div>
      <div class="bottom-cta"><button class="btn ghost" data-nav="board-red">返回基金</button><button class="btn primary" data-action="poster">${icon("share")}导出全部海报</button></div>`);
  }

  function temperatureScreen() {
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:110px">
        ${backNav("温度卡导出", { subtitle: "9:16 · 1080×1920 · 红利基金", parent: "board-red" })}
        <div class="pad">
          <div class="export-preview">
            <div class="poster-top"><span>基金看板 · 红利观察</span><span>11-27</span></div>
            <div class="poster-title"><h3>大成中证红利指数A</h3><p>090010 · 定投温度 · 本周观察</p></div>
            <div class="temp-ring"><div><b>66°</b><span>常规观察</span></div></div>
            <div class="poster-metrics">
              <div><span>综合得分</span><b>−3 分</b></div><div><span>近一年分位</span><b>65.1%</b></div>
              <div><span>股债利差</span><b>9.86pp</b></div><div><span>周线 RSI</span><b>54.1</b></div>
            </div>
            <div class="poster-foot"><span>数据来自公开接口</span><span>仅供学习研究</span></div>
          </div>
          <div class="spacer-12"></div>
          <div class="settings-group">
            <div class="settings-row"><span class="settings-icon">${icon("check")}</span><span class="settings-text"><b>导出基金</b><span>090010 大成中证红利指数A</span></span><span class="switch on"></span></div>
            <div class="settings-row"><span class="settings-icon">${icon("timer")}</span><span class="settings-text"><b>每页显示</b><span>封面和视频共用；1–60 秒</span></span><span class="settings-value">5 秒</span></div>
          </div>
          <div class="spacer-10"></div>
          <div class="note-banner">${icon("info")}封面按最新可得净值生成；当天净值未发布时使用最近净值。视频会把所选基金按列表顺序合成为一个文件。</div>
        </div>
      </div>
      <div class="bottom-cta"><button class="btn ghost" data-action="share-covers">${icon("download")}导出封面</button><button class="btn primary" data-action="share-video">${icon("share")}合成视频</button></div>`);
  }

  function widgetScreen() {
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:28px">
        ${backNav("桌面小组件", { subtitle: "PC 菜单栏的安卓等价替代", parent: "me" })}
        <div class="pad">
          <div class="widget-preview">
            <div class="w-head"><b>${icon("trend")}基金看板</b><span>11-29 23:12 更新</span></div>
            <div class="widget-value">¥179,808.10</div>
            <div class="widget-meta"><span>最近交易日收益 <b>+6,494.72</b></span><span>+7.86%</span></div>
            ${lineChart([48, 50, 47, 52, 49, 56, 53, 59, 56, 62, 59, 66, 63, 70], { height: 42, grid: false, fill: true, color: "rgba(255,255,255,.9)" })}
            <div class="widget-foot"><span>上证 <b>3,606.49</b></span><span class="up">+3.73%</span></div>
          </div>
          <div class="spacer-12"></div>
          <section class="settings-group">
            <div class="settings-row"><span class="settings-icon">${icon("widget")}</span><span class="settings-text"><b>组件尺寸</b><span>2×2 资产卡 · 4×2 指数卡</span></span><span class="settings-value">2×2</span></div>
            <div class="settings-row"><span class="settings-icon">${icon("chart")}</span><span class="settings-text"><b>上证点数</b><span>显示 3,606.49</span></span><span class="switch on"></span></div>
            <div class="settings-row"><span class="settings-icon">${icon("trend")}</span><span class="settings-text"><b>涨跌幅</b><span>显示 +3.73%</span></span><span class="switch on"></span></div>
            <div class="settings-row"><span class="settings-icon">${icon("wallet")}</span><span class="settings-text"><b>当日持仓收益</b><span>前面自动加 ¥</span></span><span class="switch on"></span></div>
            <div class="settings-row"><span class="settings-icon">${icon("eye-off")}</span><span class="settings-text"><b>金额隐藏</b><span>组件也显示 ••••</span></span><span class="switch"></span></div>
          </section>
          <div class="spacer-10"></div>
          <div class="note-banner">${icon("info")}组件数据由主 App 刷新成功后写入共享快照，刷新频率受 Android 系统预算限制，不承诺实时。</div>
        </div>
      </div>`);
  }

  function updateScreen() {
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:28px">
        ${backNav("关于与更新", { subtitle: "FundDesk · 基金看板", parent: "me" })}
        <div class="pad">
          <section class="me-brand">
            <span class="brand-icon">${icon("trend")}</span>
            <div><h2>基金看板</h2><p>Android · 1.1.0 (1) · app.funddesk.mobile</p></div>
            <span class="version">稳定版</span>
          </section>
          <div class="spacer-12"></div>
          <section class="card pad">
            <div class="card-title"><div><h3>应用更新</h3><p>检查最新 Android 安装包；下载后由系统安装器完成更新</p></div>${icon("update")}</div>
            <div class="progress-card" style="margin-top:10px;border:0;padding:0;background:transparent">
              <div style="display:flex;align-items:center;justify-content:space-between"><span style="font-size:9px;color:var(--muted)">当前版本</span><b style="font-size:10px">1.1.0</b></div>
              <div class="bar"><i style="width:0"></i></div>
              <div class="meta"><span>上次检查：今天 09:30</span><span style="color:var(--brand)">已是最新版本</span></div>
            </div>
            <button class="btn ghost block" style="margin-top:10px" data-action="check-update">${icon("refresh")}检查更新</button>
          </section>
          <div class="spacer-10"></div>
          <div class="settings-group">
            ${settingsRow("link", "GitHub 项目", "源码、Issues 与发布记录", { action: "open-github" })}
            ${settingsRow("chat", "问题反馈", "提交使用问题或功能建议", { action: "open-issues" })}
            ${settingsRow("shield", "免责声明", "仅供学习研究，不构成投资建议", { nav: "disclaimer" })}
          </div>
          <div class="spacer-10"></div>
          <p class="chart-note">行情、净值、估算和披露数据来自第三方公开接口，可能存在延迟、缺失或错误；请以基金公司、交易所等官方披露为准。</p>
        </div>
      </div>`);
  }

  function disclaimerScreen() {
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:28px">
        ${backNav("免责声明", { subtitle: "使用风险、数据来源与许可", parent: "me" })}
        <div class="pad">
          <section class="card pad">
            <div class="card-title"><div><h3>仅供学习与研究</h3><p>FundDesk 不是持牌投资顾问，不提供交易服务</p></div><span class="settings-icon">${icon("shield")}</span></div>
            <p style="margin:11px 0 0;color:var(--muted);font-size:8.5px;line-height:1.7">本软件不构成任何投资建议或操作依据，不提供基金交易、申购赎回、开户、荐股或代客理财服务。MACD、红利评分、RSI 和温度等指标仅用于研究记录，不承诺收益。</p>
          </section>
          <div class="spacer-10"></div>
          <section class="card pad">
            <h3 style="margin:0;font-size:11.5px">数据来源与准确性</h3>
            <p style="margin:9px 0 0;color:var(--muted);font-size:8.5px;line-height:1.7">行情、净值、盘中估算、披露持仓和资讯均来自第三方公开接口，可能存在延迟、缺失、冻结、口径差异或错误。历史净值和估算不代表未来表现，请以基金公司、交易所等官方披露为准。</p>
            <div class="info-banner" style="margin-top:10px">${icon("info")}所有持仓和设置只保存在本机，不依赖账号、云服务或遥测。</div>
          </section>
          <div class="spacer-10"></div>
          <section class="card pad">
            <h3 style="margin:0;font-size:11.5px">第三方组件与许可</h3>
            <p style="margin:9px 0 0;color:var(--muted);font-size:8.5px;line-height:1.7">本项目代码采用 MIT License。第三方依赖和数据的授权不因本项目许可证而改变；温度卡视频使用 OpenH264 在本机编码，H.264 专利许可需按实际分发场景评估。</p>
            <button class="btn ghost block" style="margin-top:10px" data-action="open-notices">${icon("file")}查看第三方说明</button>
          </section>
          <div class="spacer-10"></div>
          <p class="chart-note">使用本软件即表示你理解并接受上述风险；如果不同意，请停止使用。</p>
        </div>
      </div>`);
  }

  function communityScreen() {
    const channel = state.communityChannel === "wechat"
      ? { id: "wechat", label: "微信", name: "微信交流", account: "jzq301", accountLabel: "微信号", hint: "添加好友后会邀请你进群。" }
      : { id: "qq", label: "QQ 群", name: "基金看板交流群", account: "1136019309", accountLabel: "群号", hint: "也可以在 QQ「找群」中搜索群号。" };
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:28px">
        ${backNav("加入社群", { subtitle: "交流使用体验、反馈问题和提出建议", parent: "me" })}
        <div class="pad">
          <div class="segmented blue">
            <button class="${channel.id === "qq" ? "active" : ""}" data-community-channel="qq">QQ 群</button>
            <button class="${channel.id === "wechat" ? "active" : ""}" data-community-channel="wechat">微信</button>
          </div>
          <div class="spacer-12"></div>
          <div class="qr-card">
            <div class="fake-qr" aria-label="${channel.label}二维码示意图"></div>
            <div class="qr-copy"><b>${channel.name}</b><span>${channel.accountLabel} ${channel.account}</span><span>${channel.hint} 同一部手机不能扫自己的屏幕，可复制${channel.accountLabel}或保存二维码分享到另一台设备。</span><div class="account"><code>${channel.account}</code><button data-action="copy">复制${channel.accountLabel}</button></div></div>
          </div>
          <div class="spacer-10"></div>
          <div class="settings-group">
            ${settingsRow("share", "保存 / 分享二维码", "发送给另一台设备扫码", { action: "share-qr" })}
            ${settingsRow("scan", "在 QQ 中搜索", "打开 QQ 找群并粘贴群号", { action: "open-qq" })}
          </div>
          <div class="spacer-10"></div>
          <div class="info-banner">${icon("info")}社群仅用于使用交流和问题反馈，不提供荐股、代客理财或交易服务。</div>
        </div>
      </div>`);
  }

  function supportScreen() {
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:28px">
        ${backNav("支持开发", { subtitle: "自愿赞赏 · 不解锁功能 · 不影响更新", parent: "me" })}
        <div class="pad">
          <div class="info-banner">${icon("heart")}基金看板由个人利用业余时间开发和维护，所有功能免费开放。如果它帮你节省了时间，欢迎请我喝杯咖啡。</div>
          <div class="spacer-12"></div>
          <div class="qr-card">
            <div class="fake-qr" aria-label="支付宝赞赏码示意图"></div>
            <div class="qr-copy"><b>支付宝赞赏</b><span>打开支付宝扫一扫；手机端可保存后从相册识别。</span><div class="account"><button data-action="save-qr">保存二维码</button><button data-action="share-qr">分享</button></div></div>
          </div>
          <div class="spacer-10"></div>
          <div class="qr-card">
            <div class="fake-qr" aria-label="微信赞赏码示意图"></div>
            <div class="qr-copy"><b>微信赞赏</b><span>打开微信扫一扫；支付前请确认收款人名称，谨防替换。</span><div class="account"><button data-action="save-qr">保存二维码</button><button data-action="share-qr">分享</button></div></div>
          </div>
          <div class="spacer-10"></div>
          <p class="chart-note">二维码仅用于赞赏，不会收集支付信息；赞赏完全自愿。</p>
        </div>
      </div>`);
  }

  function usageGuideScreen() {
    return appShell(`
      <div class="scroll-area detail" style="padding-bottom:28px">
        ${backNav("使用向导", { subtitle: "三步批量导入持仓", parent: "me" })}
        <div class="pad">
          ${[
            ["1", "截图整理基金持仓", "在支付宝、天天基金等 App 打开持仓详情，截下持有份额和成本单价。也可以先保存 AI 导入模板，把提示词和截图发给豆包等 AI。"],
            ["2", "粘贴并预览", "点“粘贴持仓文本”，贴上 AI 生成的表格，再点“预览持仓”；已有 TSV/TXT 文件可点“导入持仓文件”。"],
            ["3", "核对并确认", "对照截图核对六位代码（保留开头的 0）、份额和每份成本。确认后去“我的持仓”查看。"]
          ].map(([number, title, copy]) => `
            <section class="card pad" style="margin-bottom:9px">
              <div style="display:flex;gap:10px;align-items:flex-start"><span style="display:grid;place-items:center;width:28px;height:28px;border-radius:9px;background:var(--brand);color:#fff;font-size:11px;font-weight:750;flex:0 0 auto">${number}</span><div><h3 style="margin:0;font-size:11.5px">${title}</h3><p style="margin:5px 0 0;color:var(--muted);font-size:8.5px;line-height:1.55">${copy}</p></div></div>
            </section>`).join("")}
          <div class="info-banner">${icon("info")}已有基金默认只补齐空白字段。需要更新已有份额或成本时，可在预览后勾选覆盖。</div>
          <div class="spacer-12"></div>
          <button class="btn primary block" data-nav="import-holdings">前往批量导入持仓</button>
        </div>
      </div>`);
  }

  function emptyScreen() {
    return appShell(`
      <div class="scroll-area with-tabs">
        ${topBar("看板", "空看板 · 数据只在本机", iconButton("plus", { variant: "primary", nav: "add-fund", label: "添加基金" }))}
        ${filterChips("all", { all: 0, holding: 0, macd: 0, red: 0 })}
        <div class="empty-state">
          <span class="empty-icon">${icon("trend")}</span>
          <h2>还没有基金</h2>
          <p>先添加一只自选基金，或从支付宝、天天基金的持仓截图批量导入。也可以导入桌面端完整备份。</p>
          <div class="empty-actions"><button class="btn primary" data-nav="add-fund">${icon("plus")}添加基金</button><button class="btn ghost" data-nav="import-holdings">从备份导入</button></div>
          <button class="text-link" data-nav="usage-guide" style="margin-top:12px">查看使用向导</button>
        </div>
      </div>`, { activeTab: "board", root: true });
  }

  function offlineScreen() {
    return appShell(`
      <div class="scroll-area with-tabs">
        ${topBar("看板", "弱网状态 · 保留上次数据", iconButton("refresh", { action: "refresh", label: "刷新" }))}
        ${filterChips("all")}
        <div class="pad">
          <div class="note-banner" style="margin-bottom:9px">${icon("cloud-off")}离线 · 数据截至 11-29 23:12；本地持仓仍可编辑，恢复网络后回到前台会补拉一次。</div>
          ${hero()}
          <div class="spacer-12"></div>
          ${indexStrip(3)}
          <div class="spacer-12"></div>
          <div class="section-head"><h3>我的自选 <span>8 只</span></h3><button class="link">重试</button></div>
          <div class="fund-list">${FUNDS.slice(0, 3).map((fund) => fundCard(fund)).join("")}</div>
          <div class="spacer-12"></div>
          <div class="info-banner">${icon("info")}刷新失败不会清空旧数据；单只基金失败只标记该行。</div>
        </div>
      </div>`, { activeTab: "board", root: true });
  }

  const SCREEN_RENDERERS = {
    "board-all": () => boardScreen("all"),
    "board-holdings": () => boardScreen("holdings"),
    "board-macd": () => boardScreen("macd"),
    "board-red": () => boardScreen("red"),
    "board-table": () => appShell(boardTableBody(), { activeTab: "board", root: true }),
    "detail-holdings": detailHoldingsScreen,
    "detail-estimate": detailEstimateScreen,
    "detail-history": detailHistoryScreen,
    "detail-returns": detailReturnsScreen,
    "detail-profile": detailProfileScreen,
    "detail-observation": detailObservationScreen,
    "detail-red": detailRedScreen,
    "detail-news": detailNewsScreen,
    "market": marketScreen,
    "market-index": marketIndexScreen,
    "futures": futuresScreen,
    "futures-detail": futuresDetailScreen,
    "me": meScreen,
    "add-fund": addFundScreen,
    "holding-edit": holdingEditScreen,
    "board-actions": boardActionsScreen,
    "board-options": boardOptionsScreen,
    "import-holdings": importHoldingsScreen,
    "import-preview": importPreviewScreen,
    "data-backup": dataBackupScreen,
    "backup-preview": backupPreviewScreen,
    "red-index": redIndexScreen,
    "temperature": temperatureScreen,
    "widget": widgetScreen,
    "usage-guide": usageGuideScreen,
    "settings": settingsScreen,
    "update": updateScreen,
    "disclaimer": disclaimerScreen,
    "community": communityScreen,
    "support": supportScreen,
    "stock-detail": stockDetailScreen,
    "empty": emptyScreen,
    "offline": offlineScreen
  };

  const OVERVIEW_SCREENS = [
    ["board-all", "看板 · 全部自选", "总资产、指数与基金卡片"],
    ["board-table", "看板 · 表格视图", "冻结首列，保留全部字段"],
    ["board-red", "看板 · 红利观察", "组内摘要与红利指数"],
    ["detail-estimate", "详情 · 盘中估算", "目标 ETF 与触摸图表"],
    ["detail-observation", "详情 · MACD 观察", "评分、双图与指标"],
    ["detail-red", "详情 · 红利估值", "得分、四锚与 RSI"],
    ["market", "行情中心", "九指数、资金流与板块"],
    ["futures", "期货 · 深色", "外盘列表与分时 sparkline"],
    ["futures-detail", "期货详情", "五周期与报价统计"],
    ["me", "我的", "本地数据与设置入口"],
    ["data-backup", "数据与备份", "v4/v3、恢复点与导入"],
    ["temperature", "温度卡导出", "9:16 PNG 与合并视频"]
  ];

  const app = $("#app");
  const reviewLayout = $("#reviewLayout");
  const overview = $("#overview");
  const overviewGrid = $("#overviewGrid");
  const screenList = $("#screenList");
  const notesTitle = $("#notesTitle");
  const notesSummary = $("#notesSummary");
  const notesFeatures = $("#notesFeatures");
  const notesDecision = $("#notesDecision");
  const screenSlug = $("#screenSlug");
  const stageCaption = $("#stageCaption");
  const screenCount = $("#screenCount");
  const params = new URLSearchParams(location.search);
  const onlyScreen = params.get("only");
  const overviewMode = params.has("overview");

  if (params.get("theme") === "dark") state.theme = "dark";
  if (onlyScreen && SCREEN_RENDERERS[onlyScreen]) state.screen = onlyScreen;
  if (state.screen === "detail-red") state.detailFundCode = "090010";

  function activeMeta() {
    return SCREEN_META[state.screen] || SCREEN_META["board-all"];
  }

  function screenIndex() {
    const index = SCREEN_ORDER.indexOf(state.screen);
    return index < 0 ? 1 : index + 1;
  }

  function updateNotes() {
    const meta = activeMeta();
    notesTitle.textContent = meta.title;
    notesSummary.textContent = meta.summary;
    notesDecision.textContent = meta.decision;
    notesFeatures.innerHTML = meta.features.map((feature) => `<li>${feature}</li>`).join("");
    screenSlug.textContent = state.screen;
    const index = screenIndex();
    const group = SCREEN_GROUPS.find((item) => item.items.some(([id]) => id === state.screen));
    const label = group ? group.label : "页面";
    stageCaption.innerHTML = `<span class="stage-index">${String(index).padStart(2, "0")}</span><div><strong>${meta.title}</strong><small>${label}</small></div>`;
    $$(".screen-link").forEach((button) => {
      button.classList.toggle("active", button.dataset.screen === state.screen);
    });
    screenCount.textContent = `${SCREEN_ORDER.length} 屏`;
    $$("[data-theme-button]").forEach((button) => {
      button.classList.toggle("active", button.dataset.themeButton === state.theme);
    });
  }

  function renderCurrent() {
    const renderer = SCREEN_RENDERERS[state.screen] || SCREEN_RENDERERS["board-all"];
    if (state.screen === "detail-red") state.detailFundCode = "090010";
    app.innerHTML = renderer();
    app.classList.toggle("dark", state.theme === "dark");
    const activeDetailTab = $(".detail-tab.active", app);
    const detailBar = $(".detail-tabs", app);
    if (activeDetailTab && detailBar) {
      detailBar.scrollLeft = Math.max(0, activeDetailTab.offsetLeft - detailBar.clientWidth / 2 + activeDetailTab.clientWidth / 2);
    }
    updateNotes();
    app.scrollTop = 0;
  }

  function renderScreenList() {
    let index = 0;
    screenList.innerHTML = SCREEN_GROUPS.map((group) => `
      <div class="screen-group-title">${group.label}</div>
      ${group.items.map(([id, label]) => {
        index += 1;
        return `<button class="screen-link" data-screen="${id}">
          <span class="idx">${String(index).padStart(2, "0")}</span>
          <span>${label}</span><span class="dot"></span>
        </button>`;
      }).join("")}
    `).join("");
  }

  function showToast(message) {
    const old = $(".app-toast");
    if (old) old.remove();
    const toast = document.createElement("div");
    toast.className = "app-toast";
    toast.textContent = message;
    app.append(toast);
    window.setTimeout(() => toast.remove(), 2200);
  }

  function go(screen, { fundCode = "", resetFund = false } = {}) {
    const target = screen === "board" ? "board-all" : screen;
    if (!SCREEN_RENDERERS[target]) return;
    if (fundCode) state.detailFundCode = fundCode;
    if (resetFund) {
      state.detailFundCode = target === "detail-red"
        ? "090010"
        : target.startsWith("detail-")
          ? "007300"
          : null;
    }
    if (target === "detail-red") state.detailFundCode = "090010";
    if (target !== "futures") state.futuresAddOpen = false;
    state.screen = target;
    renderCurrent();
    if (document.body.classList.contains("overview-only")) {
      showReview();
    }
  }

  function goBack() {
    const parent = SCREEN_PARENT[state.screen] || "board-all";
    if (state.screen === "detail-observation" || state.screen === "detail-red") {
      const fund = FUNDS.find((item) => item.code === state.detailFundCode);
      if (fund?.groups.includes("red") && !fund.groups.includes("macd")) go("board-red");
      else if (fund?.groups.includes("macd")) go("board-macd");
      else go(parent);
      return;
    }
    go(parent);
  }

  function closeSheet() {
    if (state.screen === "add-fund") go("board-all");
    else if (state.screen === "board-actions") go("board-red", { fundCode: "090010" });
    else if (state.screen === "board-options") go("board-table");
    else if (state.screen === "holding-edit") go("detail-holdings");
    else if (state.futuresAddOpen) {
      state.futuresAddOpen = false;
      renderCurrent();
    } else goBack();
  }

  function openOnly() {
    const url = `${location.pathname}?only=${encodeURIComponent(state.screen)}&theme=${state.theme}`;
    window.open(url, "_blank", "noopener");
  }

  function setTheme(theme) {
    state.theme = theme;
    renderCurrent();
    if (!overview.hidden) renderOverview();
  }

  function renderOverview() {
    overviewGrid.innerHTML = OVERVIEW_SCREENS.map(([id, title, subtitle], index) => {
      const savedScreen = state.screen;
      state.screen = id;
      if (id === "detail-red") state.detailFundCode = "090010";
      if (id.startsWith("detail-") && id !== "detail-red") state.detailFundCode = "007300";
      let content = SCREEN_RENDERERS[id]();
      state.screen = savedScreen;
      const isDark = state.theme === "dark" || id === "futures" || id === "futures-detail";
      return `
        <article class="overview-card" data-overview-screen="${id}">
          <div class="overview-card-head"><b>${String(index + 1).padStart(2, "0")} ${title}</b><span>${subtitle}</span></div>
          <div class="mini-phone"><div class="app ${isDark ? "dark" : ""}">${content}</div></div>
        </article>`;
    }).join("");
    $$(".overview-card").forEach((card) => card.addEventListener("click", () => {
      go(card.dataset.overviewScreen, { resetFund: true });
      showReview();
    }));
  }

  function showOverview() {
    renderOverview();
    overview.hidden = false;
    reviewLayout.style.display = "none";
    document.body.classList.add("overview-only");
    $("#overviewButton").classList.add("is-on");
    $("#interactiveButton").classList.remove("is-on");
  }

  function showReview() {
    overview.hidden = true;
    reviewLayout.style.display = "grid";
    document.body.classList.remove("overview-only");
    $("#overviewButton").classList.remove("is-on");
    $("#interactiveButton").classList.add("is-on");
    renderCurrent();
  }

  document.addEventListener("click", (event) => {
    const themeButton = event.target.closest("[data-theme-button]");
    if (themeButton) {
      setTheme(themeButton.dataset.themeButton);
      return;
    }

    const setThemeButton = event.target.closest("[data-set-theme]");
    if (setThemeButton) {
      const next = setThemeButton.dataset.setTheme;
      if (next !== "system") setTheme(next);
      else {
        state.theme = "light";
        renderCurrent();
      }
      showToast(next === "system" ? "跟随系统：当前预览使用浅色" : `已切换为${next === "dark" ? "深色" : "浅色"}`);
      return;
    }

    const refreshButton = event.target.closest("[data-refresh-interval]");
    if (refreshButton) {
      refreshButton.parentElement.querySelectorAll("button").forEach((button) => button.classList.remove("active"));
      refreshButton.classList.add("active");
      showToast(`自动刷新间隔已设为 ${refreshButton.dataset.refreshInterval} 秒`);
      return;
    }

    const marketCategory = event.target.closest("[data-market-category]");
    if (marketCategory) {
      state.marketCategory = marketCategory.dataset.marketCategory;
      renderCurrent();
      return;
    }

    const communityChannel = event.target.closest("[data-community-channel]");
    if (communityChannel) {
      state.communityChannel = communityChannel.dataset.communityChannel;
      renderCurrent();
      return;
    }

    const redIndex = event.target.closest("[data-red-index]");
    if (redIndex) {
      state.redIndex = redIndex.dataset.redIndex;
      renderCurrent();
      return;
    }

    const futuresTab = event.target.closest("[data-futures-tab]");
    if (futuresTab) {
      state.futuresTab = futuresTab.dataset.futuresTab;
      renderCurrent();
      return;
    }

    const nav = event.target.closest("[data-nav]");
    if (nav) {
      const destination = nav.dataset.nav;
      if (destination === "back") {
        goBack();
        return;
      }
      if (destination === "market-index" && nav.dataset.index != null) state.marketIndex = Number(nav.dataset.index);
      if (destination === "futures-detail" && nav.dataset.futures != null) state.futuresIndex = Number(nav.dataset.futures);
      if (nav.dataset.fund) state.detailFundCode = nav.dataset.fund;
      go(destination, { fundCode: nav.dataset.fund || "" });
      return;
    }

    const sheetCloseButton = event.target.closest("button[data-close-sheet]");
    const isBackdrop = event.target.classList.contains("sheet-backdrop");
    if (sheetCloseButton || isBackdrop) {
      closeSheet();
      return;
    }

    const screenLink = event.target.closest("[data-screen]");
    if (screenLink) {
      go(screenLink.dataset.screen, { resetFund: true });
      showReview();
      return;
    }

    const action = event.target.closest("[data-action]")?.dataset.action;
    if (!action) return;
    switch (action) {
      case "toggle-amount":
        state.amountHidden = !state.amountHidden;
        renderCurrent();
        break;
      case "fill-search": {
        const input = $("#fund-search");
        if (input) {
          input.value = event.target.closest("[data-value]")?.dataset.value || "";
          input.focus();
        }
        break;
      }
      case "open-guide":
        go("usage-guide");
        break;
      case "add-futures":
        state.futuresAddOpen = true;
        renderCurrent();
        break;
      case "sort-futures":
        showToast("已切换默认顺序 / 涨跌幅排序");
        break;
      case "refresh":
        showToast("正在刷新；失败时保留上次数据");
        break;
      case "share":
        showToast("已打开 Android 分享面板");
        break;
      case "share-qr":
        showToast("二维码已准备好，可通过系统分享发送");
        break;
      case "save-qr":
        showToast("二维码已保存到相册（示意）");
        break;
      case "copy":
        if (navigator.clipboard) navigator.clipboard.writeText(state.communityChannel === "wechat" ? "jzq301" : "1136019309").catch(() => {});
        showToast(`已复制${state.communityChannel === "wechat" ? "微信号 jzq301" : "群号 1136019309"}`);
        break;
      case "export-full":
        showToast("已生成完整 v4 备份，打开分享面板");
        break;
      case "export-holdings":
        showToast("持仓 TSV 已生成，打开分享面板");
        break;
      case "import-board":
        go("backup-preview");
        break;
      case "choose-import-file":
        showToast("Android 系统文件选择器已打开（示意）");
        break;
      case "template":
        showToast("AI 模板已保存，可分享到豆包等工具");
        break;
      case "focus-import":
        $("textarea")?.focus();
        break;
      case "complete-import":
        showToast("导入完成：新增 1 只，更新 1 只");
        window.setTimeout(() => go("board-all"), 700);
        break;
      case "confirm-restore":
        showToast("恢复完成，已保留恢复前看板");
        window.setTimeout(() => go("board-all"), 700);
        break;
      case "restore-point":
        showToast("已创建当前看板恢复点，准备恢复（示意）");
        break;
      case "poster":
        showToast("正在生成 4 张 1080×1920 红利指数海报");
        break;
      case "share-covers":
        showToast("已生成封面，打开分享面板（示意）");
        break;
      case "share-video":
        showToast("正在合成 1 个视频，完成后打开分享面板");
        break;
      case "check-update":
        showToast("已检查：当前 1.1.0 是最新版本");
        break;
      case "open-github":
        window.open("https://github.com/JazZ301/FundDesk", "_blank", "noopener");
        break;
      case "open-issues":
        window.open("https://github.com/JazZ301/FundDesk/issues/new", "_blank", "noopener");
        break;
      case "open-notices":
        showToast("第三方许可说明随安装包提供，可在系统文件中查看");
        break;
      case "open-qq":
        if (state.communityChannel === "wechat") showToast("请在微信中搜索微信号 jzq301");
        else showToast("请在 QQ 中搜索群号 1136019309");
        break;
      case "target-etf":
        showToast("展开目标 ETF 持仓（设计示意）");
        break;
      case "detail-more":
        go("board-actions", { fundCode: state.detailFundCode || "007300" });
        break;
      case "range":
        event.target.closest(".chip-row")?.querySelectorAll(".mini-chip").forEach((button) => button.classList.remove("active"));
        event.target.closest(".mini-chip")?.classList.add("active");
        showToast("已切换区间，图表将重新取样");
        break;
      default:
        break;
    }
  });

  $("#overviewButton").addEventListener("click", showOverview);
  $("#interactiveButton").addEventListener("click", showReview);
  $("#openOnlyButton").addEventListener("click", openOnly);
  window.addEventListener("hashchange", () => {});

  renderScreenList();
  renderCurrent();
  if (onlyScreen) {
    document.body.classList.add("only");
    overview.hidden = true;
    document.body.classList.remove("overview-only");
  } else if (overviewMode) {
    showOverview();
  } else {
    $("#interactiveButton").classList.add("is-on");
  }

  window.__mobileDesign = {
    screens: SCREEN_ORDER,
    go,
    setTheme,
    state
  };
})();
