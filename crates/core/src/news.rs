//! 基金详情页的「主题新闻」。
//!
//! 只服务行业/主题类基金：先按基金名称识别主题（宽基、债券、货币、红利/低波等
//! 风格指数一律不识别），再用主题关键词检索公开资讯，本地按主题词复核相关性，
//! 最后按发布时间倒序返回。资讯标题和摘要保留来源原意，不做改写。

use crate::provider::{read_response, MarketClient, ProviderError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

const DEFAULT_NEWS_BASE: &str = "https://search-api-web.eastmoney.com";
const NEWS_PATH: &str = "/search/jsonp";
const REQUEST_PAGE_SIZE: usize = 24;
const SUMMARY_MAX_CHARS: usize = 120;

/// 一个可识别的基金主题。`keyword` 用于资讯检索，`terms` 用于本地相关性复核。
#[derive(Clone, Copy, Debug)]
pub struct ThemeSpec {
    pub label: &'static str,
    pub keyword: &'static str,
    pub terms: &'static [&'static str],
}

/// 主题白名单，顺序即优先级：先具体行业，再宽泛主题。
/// 未命中任何一条的基金视为非主题基金，详情页不展示新闻模块。
static THEMES: &[ThemeSpec] = &[
    ThemeSpec {
        label: "金融科技",
        keyword: "金融科技",
        terms: &["金融科技", "数字货币", "区块链", "跨境支付"],
    },
    ThemeSpec {
        label: "半导体",
        keyword: "半导体",
        terms: &[
            "半导体",
            "芯片",
            "集成电路",
            "晶圆",
            "封测",
            "光刻",
            "存储芯片",
        ],
    },
    ThemeSpec {
        label: "机器人",
        keyword: "机器人",
        terms: &["机器人", "减速器", "伺服", "机器视觉"],
    },
    ThemeSpec {
        label: "人工智能",
        keyword: "人工智能",
        terms: &["人工智能", "ai", "大模型", "算力", "算法", "机器学习"],
    },
    ThemeSpec {
        label: "新能源汽车",
        keyword: "新能源汽车",
        terms: &[
            "新能源车",
            "新能源汽车",
            "动力电池",
            "锂电池",
            "充电桩",
            "整车",
        ],
    },
    ThemeSpec {
        label: "智能汽车",
        keyword: "智能汽车",
        terms: &["智能汽车", "智能驾驶", "汽车零部件", "车联网", "汽车"],
    },
    ThemeSpec {
        label: "光伏",
        keyword: "光伏",
        terms: &["光伏", "太阳能", "硅料", "硅片", "组件"],
    },
    ThemeSpec {
        label: "新能源",
        keyword: "新能源",
        terms: &["新能源", "储能", "风电", "氢能", "核电", "电池"],
    },
    ThemeSpec {
        label: "电力",
        keyword: "电力",
        terms: &["电力", "电网", "水电", "绿电", "公用事业"],
    },
    ThemeSpec {
        label: "环保",
        keyword: "环保",
        terms: &["环保", "碳中和", "低碳", "环境治理", "污水", "固废", "节能"],
    },
    ThemeSpec {
        label: "通信",
        keyword: "通信",
        terms: &["通信", "5g", "光模块", "光通信", "cpo", "运营商"],
    },
    ThemeSpec {
        label: "军工",
        keyword: "军工",
        terms: &["军工", "国防", "航空航天", "导弹", "兵器", "船舶", "卫星"],
    },
    ThemeSpec {
        label: "低空经济",
        keyword: "低空经济",
        terms: &["低空经济", "无人机", "飞行汽车"],
    },
    ThemeSpec {
        label: "医药",
        keyword: "医药",
        terms: &[
            "医药",
            "医疗",
            "生物医药",
            "生物科技",
            "创新药",
            "中药",
            "疫苗",
            "cxo",
            "器械",
            "大健康",
            "医保",
            "制药",
        ],
    },
    ThemeSpec {
        label: "白酒",
        keyword: "白酒",
        terms: &["白酒", "酒类", "中证酒", "酒指数"],
    },
    ThemeSpec {
        label: "食品饮料",
        keyword: "食品饮料",
        terms: &["食品饮料", "食品", "饮料", "乳业", "调味品", "啤酒"],
    },
    ThemeSpec {
        label: "家电",
        keyword: "家电",
        terms: &["家电", "家用电器"],
    },
    ThemeSpec {
        label: "旅游",
        keyword: "旅游",
        terms: &["旅游", "酒店", "餐饮", "景区", "免税"],
    },
    ThemeSpec {
        label: "消费",
        keyword: "消费",
        terms: &["消费", "零售", "商贸"],
    },
    ThemeSpec {
        label: "农业",
        keyword: "农业",
        terms: &[
            "农业",
            "养殖",
            "畜牧",
            "种业",
            "饲料",
            "农产品",
            "豆粕",
            "猪肉",
        ],
    },
    ThemeSpec {
        label: "银行",
        keyword: "银行",
        terms: &["银行"],
    },
    ThemeSpec {
        label: "非银金融",
        keyword: "非银金融",
        terms: &["非银金融", "证券保险", "保险", "多元金融"],
    },
    ThemeSpec {
        label: "证券",
        keyword: "券商",
        terms: &["证券公司", "券商", "证券行业", "证券指数", "全指证券"],
    },
    ThemeSpec {
        label: "房地产",
        keyword: "房地产",
        terms: &["房地产", "地产", "不动产", "物业"],
    },
    ThemeSpec {
        label: "建筑材料",
        keyword: "建筑材料",
        terms: &["建筑材料", "建材", "水泥", "玻璃", "防水", "管材"],
    },
    ThemeSpec {
        label: "基建",
        keyword: "基建",
        terms: &["基建", "基础设施", "建筑工程", "工程建设", "建筑"],
    },
    ThemeSpec {
        label: "钢铁",
        keyword: "钢铁",
        terms: &["钢铁", "特钢"],
    },
    ThemeSpec {
        label: "煤炭",
        keyword: "煤炭",
        terms: &["煤炭", "焦煤", "动力煤"],
    },
    ThemeSpec {
        label: "黄金",
        keyword: "黄金",
        terms: &["黄金", "贵金属", "白银", "金矿", "金银"],
    },
    ThemeSpec {
        label: "有色金属",
        keyword: "有色金属",
        terms: &["有色金属", "有色", "稀土", "铜", "铝", "小金属", "稀有金属"],
    },
    ThemeSpec {
        label: "石油能源",
        keyword: "原油",
        terms: &["原油", "石油", "油气", "天然气", "能源化工"],
    },
    ThemeSpec {
        label: "化工",
        keyword: "化工",
        terms: &["化工", "化学", "新材料", "氟化工", "磷化工"],
    },
    ThemeSpec {
        label: "云计算",
        keyword: "云计算",
        terms: &["云计算", "大数据", "数据中心", "idc", "服务器"],
    },
    ThemeSpec {
        label: "软件",
        keyword: "软件",
        terms: &[
            "软件",
            "计算机",
            "信创",
            "网络安全",
            "操作系统",
            "工业软件",
            "信息技术",
        ],
    },
    ThemeSpec {
        label: "传媒",
        keyword: "传媒",
        terms: &[
            "传媒",
            "游戏",
            "影视",
            "动漫",
            "短剧",
            "文化",
            "出版",
            "元宇宙",
            "电竞",
        ],
    },
    ThemeSpec {
        label: "互联网",
        keyword: "互联网",
        terms: &[
            "互联网",
            "中概互联",
            "海外互联",
            "电商",
            "电子商务",
            "平台经济",
        ],
    },
    ThemeSpec {
        label: "电子",
        keyword: "电子元件",
        terms: &["电子", "面板", "pcb", "元件", "消费电子", "led"],
    },
    ThemeSpec {
        label: "科技",
        keyword: "科技",
        terms: &["科技", "硬科技", "高新技术"],
    },
    ThemeSpec {
        label: "央企国企",
        keyword: "央企改革",
        terms: &["央企", "国企改革", "国有企业", "国资"],
    },
    ThemeSpec {
        label: "教育",
        keyword: "教育",
        terms: &["教育", "职业教育"],
    },
    ThemeSpec {
        label: "物流",
        keyword: "物流",
        terms: &["物流", "快递", "航运", "港口", "交通运输", "航空运输"],
    },
    ThemeSpec {
        label: "大宗商品",
        keyword: "大宗商品",
        terms: &["大宗商品"],
    },
];

/// 债券、货币、存单、固收等品种没有行业主题，直接排除。
fn is_asset_class(kind: &str) -> bool {
    ["货币", "债券", "理财", "存单", "短债", "固收", "偏债"]
        .iter()
        .any(|mark| kind.contains(mark))
}

/// 按基金名称和类型识别主题；返回 `None` 表示非主题基金。
pub fn theme_for_fund(name: &str, kind: &str) -> Option<&'static ThemeSpec> {
    if is_asset_class(kind) {
        return None;
    }
    let haystack = name.to_lowercase();
    THEMES
        .iter()
        .find(|theme| theme.terms.iter().any(|term| haystack.contains(term)))
}

/// 主题展示名，供详情页决定是否展示标签。
pub fn theme_label(name: &str, kind: &str) -> Option<&'static str> {
    theme_for_fund(name, kind).map(|theme| theme.label)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeNewsItem {
    pub title: String,
    pub source: String,
    /// 来源发布时间，格式 `YYYY-MM-DD HH:MM:SS`。
    pub published_at: String,
    pub summary: String,
    pub url: String,
    /// 消息面归类，用于解释净值波动，例如「政策」「价格」「业绩」。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
}

/// 影响面标签，按「政策 → 价格 → 业绩 → 资金 → 机构」优先级取第一个命中项。
static IMPACT_TAGS: &[(&str, &[&str])] = &[
    (
        "政策",
        &[
            "政策",
            "监管",
            "规划",
            "补贴",
            "关税",
            "出口管制",
            "国务院",
            "发改委",
            "工信部",
            "证监会",
            "央行",
            "降准",
            "降息",
            "立法",
            "标准",
            "指导意见",
            "试点",
        ],
    ),
    (
        "价格",
        &[
            "涨价", "降价", "提价", "报价", "价格", "涨超", "跌超", "大涨", "大跌", "涨停", "跌停",
            "暴涨", "暴跌", "新高", "新低", "上调", "下调",
        ],
    ),
    (
        "业绩",
        &[
            "业绩", "财报", "营收", "净利", "预增", "预亏", "扭亏", "订单", "中标", "签约", "扩产",
            "投产", "毛利",
        ],
    ),
    (
        "资金",
        &[
            "资金",
            "北向",
            "主力",
            "融资",
            "申购",
            "赎回",
            "净流入",
            "净流出",
            "成交额",
        ],
    ),
    ("机构", &["研报", "评级", "目标价", "机构", "分析师"]),
];

pub fn impact_tag(title: &str, summary: &str) -> Option<&'static str> {
    let text = format!("{title}{summary}").to_lowercase();
    IMPACT_TAGS.iter().find_map(|(label, words)| {
        words
            .iter()
            .any(|word| text.contains(word))
            .then_some(*label)
    })
}

/// 去掉 `<em>` 等标签并还原常见 HTML 实体。
pub fn clean_text(raw: &str) -> String {
    let mut stripped = String::with_capacity(raw.len());
    let mut in_tag = false;
    for character in raw.chars() {
        match character {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => stripped.push(character),
            _ => {}
        }
    }
    let decoded = decode_entities(&stripped);
    decoded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        let Some(end) = tail.find(';').filter(|end| *end <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let entity = &tail[1..end];
        let replacement = match entity {
            "nbsp" => Some(' '),
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            _ => entity.strip_prefix('#').and_then(|digits| {
                let value = if let Some(hex) = digits
                    .strip_prefix('x')
                    .or_else(|| digits.strip_prefix('X'))
                {
                    u32::from_str_radix(hex, 16).ok()?
                } else {
                    digits.parse::<u32>().ok()?
                };
                char::from_u32(value)
            }),
        };
        match replacement {
            Some(character) => {
                out.push(character);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn truncate_summary(text: &str) -> String {
    let mut summary = text.to_string();
    if summary.chars().count() > SUMMARY_MAX_CHARS {
        summary = summary.chars().take(SUMMARY_MAX_CHARS).collect::<String>();
        summary.push('…');
    }
    summary
}

fn jsonp_payload(text: &str) -> Result<Value, ProviderError> {
    let body = text.trim();
    let start = body
        .find('(')
        .ok_or_else(|| ProviderError::Parse("资讯响应缺少回调".to_string()))?;
    let end = body
        .rfind(')')
        .ok_or_else(|| ProviderError::Parse("资讯响应缺少结尾".to_string()))?;
    if end <= start {
        return Err(ProviderError::Parse("资讯响应不是有效 JSONP".to_string()));
    }
    serde_json::from_str(&body[start + 1..end])
        .map_err(|error| ProviderError::Parse(error.to_string()))
}

/// 解析东财资讯搜索的 JSONP 响应。无结果时返回空列表，而不是错误。
pub fn decode_news(text: &str) -> Result<Vec<ThemeNewsItem>, ProviderError> {
    let value = jsonp_payload(text)?;
    if let Some(code) = value.get("code").and_then(Value::as_i64) {
        if code != 0 {
            return Err(ProviderError::Parse(format!("资讯接口返回错误码 {code}")));
        }
    }
    let rows = value
        .pointer("/result/cmsArticleWebOld")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut items = Vec::new();
    for row in rows {
        let title = row
            .get("title")
            .and_then(Value::as_str)
            .map(clean_text)
            .unwrap_or_default();
        let url = row
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        let published_at = row
            .get("date")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if title.is_empty() || !is_http_url(&url) || published_at.is_empty() {
            continue;
        }
        let summary = row
            .get("content")
            .and_then(Value::as_str)
            .map(clean_text)
            .unwrap_or_default();
        let source = row
            .get("mediaName")
            .and_then(Value::as_str)
            .map(clean_text)
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "东方财富".to_string());
        let tag = impact_tag(&title, &summary).map(str::to_string);
        items.push(ThemeNewsItem {
            title,
            source,
            published_at,
            summary: truncate_summary(&summary),
            url,
            tag,
        });
    }
    sort_and_dedupe(&mut items);
    Ok(items)
}

fn is_http_url(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

fn sort_and_dedupe(items: &mut Vec<ThemeNewsItem>) {
    // 发布时间固定为 `YYYY-MM-DD HH:MM:SS`，可直接按字符串倒序。
    items.sort_by(|left, right| right.published_at.cmp(&left.published_at));
    let mut seen = std::collections::HashSet::new();
    items.retain(|item| seen.insert(item.url.clone()));
}

fn relevance(item: &ThemeNewsItem, terms: &[&str]) -> bool {
    let text = format!("{}{}", item.title, item.summary).to_lowercase();
    terms.iter().any(|term| text.contains(term))
}

/// 本地复核主题相关性，再按时间倒序截取。
pub fn select_news(
    mut items: Vec<ThemeNewsItem>,
    terms: &[&str],
    limit: usize,
) -> Vec<ThemeNewsItem> {
    items.retain(|item| relevance(item, terms));
    sort_and_dedupe(&mut items);
    items.truncate(limit.max(1));
    items
}

impl MarketClient {
    /// 按主题关键词检索资讯。响应是 JSONP，需手动解包。
    pub async fn theme_news(
        &self,
        keyword: &str,
        terms: &[&str],
        limit: usize,
    ) -> Result<Vec<ThemeNewsItem>, ProviderError> {
        let _permit = self.upstream_permit().await?;
        let sources = self.sources();
        let configured = sources.eastmoney.search_news.trim();
        let base = if configured.is_empty() {
            DEFAULT_NEWS_BASE
        } else {
            configured
        };
        let url = self.endpoint(base, "eastmoney.searchNews", NEWS_PATH)?;
        let param = serde_json::json!({
            "uid": "",
            "keyword": keyword,
            "type": ["cmsArticleWebOld"],
            "client": "web",
            "clientType": "web",
            "clientVersion": "curr",
            "param": {
                "cmsArticleWebOld": {
                    "searchScope": "default",
                    "sort": "time",
                    "pageIndex": 1,
                    "pageSize": REQUEST_PAGE_SIZE,
                    "preTag": "<em>",
                    "postTag": "</em>"
                }
            }
        })
        .to_string();
        let response = self
            .http()
            .get(&url)
            .query(&[("cb", "funddesk"), ("param", param.as_str())])
            .header(reqwest::header::USER_AGENT, self.user_agent())
            .send()
            .await?
            .error_for_status()?;
        let bytes = read_response(response).await?;
        let text = String::from_utf8_lossy(&bytes);
        let items = decode_news(&text)?;
        Ok(select_news(items, terms, limit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_industry_funds_and_skips_broad_indices() {
        assert_eq!(
            theme_label("国泰CES半导体芯片行业ETF联接C", "指数型-股票"),
            Some("半导体")
        );
        assert_eq!(
            theme_label("广发中证全指建筑材料指数C", "指数型-股票"),
            Some("建筑材料")
        );
        assert_eq!(
            theme_label("华夏中证全指证券公司ETF联接A", "指数型-股票"),
            Some("证券")
        );
        assert_eq!(theme_label("华安医疗ETF联接A", "指数型-股票"), Some("医药"));
        assert_eq!(theme_label("华夏黄金ETF联接A", "指数型-股票"), Some("黄金"));
        assert_eq!(
            theme_label("华夏恒生科技ETF联接", "指数型-股票"),
            Some("科技")
        );
        assert_eq!(theme_label("易方达沪深300ETF联接C", "指数型-股票"), None);
        assert_eq!(theme_label("华夏中证A500ETF联接A", "指数型-股票"), None);
        assert_eq!(
            theme_label("华夏国证自由现金流ETF联接A", "指数型-股票"),
            None
        );
        assert_eq!(
            theme_label("华泰柏瑞中证红利低波ETF联接Y", "指数型-股票"),
            None
        );
        assert_eq!(theme_label("华夏上证科创板50ETF", "指数型-股票"), None);
    }

    #[test]
    fn skips_bond_and_money_funds_even_with_theme_words() {
        assert_eq!(theme_label("某某半导体债券", "债券型-混合二级"), None);
        assert_eq!(theme_label("某某黄金货币", "货币型"), None);
        assert_eq!(theme_label("某某医药固收+", "固收+"), None);
    }

    #[test]
    fn prefers_specific_theme_over_generic_one() {
        assert_eq!(
            theme_label("华夏中证新能源汽车ETF", "指数型-股票"),
            Some("新能源汽车")
        );
        assert_eq!(
            theme_label("某某金融科技指数", "指数型-股票"),
            Some("金融科技")
        );
        assert_eq!(
            theme_label("某某中证光伏产业指数", "指数型-股票"),
            Some("光伏")
        );
    }

    #[test]
    fn handles_common_index_names_without_false_positives() {
        assert_eq!(
            theme_label("鹏华中证酒ETF联接A", "指数型-股票"),
            Some("白酒")
        );
        assert_eq!(
            theme_label("前海开源金银珠宝混合A", "混合型-偏股"),
            Some("黄金")
        );
        assert_eq!(
            theme_label("华宝中证电子50ETF", "指数型-股票"),
            Some("电子")
        );
        assert_eq!(
            theme_label("华夏中证电子商务主题ETF", "指数型-股票"),
            Some("互联网")
        );
        // 基金公司名称里的“证券”不应把产品判成证券行业基金。
        assert_eq!(theme_label("中银证券优势成长混合A", "混合型-偏股"), None);
        assert_eq!(
            theme_label("易方达中证科技50ETF", "指数型-股票"),
            Some("科技")
        );
    }

    #[test]
    fn cleans_highlight_tags_and_entities() {
        assert_eq!(
            clean_text("  <em>半导体</em>&nbsp;板块 &amp; 设备\n走强 "),
            "半导体 板块 & 设备 走强"
        );
        assert_eq!(clean_text("&#39;稀土&#39;涨价"), "'稀土'涨价");
    }

    #[test]
    fn truncates_long_summaries() {
        let text = "甲".repeat(SUMMARY_MAX_CHARS + 20);
        let summary = truncate_summary(&text);
        assert_eq!(summary.chars().count(), SUMMARY_MAX_CHARS + 1);
        assert!(summary.ends_with('…'));
    }

    #[test]
    fn decodes_jsonp_response_sorted_by_time() {
        let payload = r#"funddesk({"code":0,"result":{"cmsArticleWebOld":[
            {"date":"2026-12-05 09:00:00","title":"旧 <em>半导体</em> 消息","content":"内容 A","mediaName":"财联社","url":"https://finance.eastmoney.com/a/2.html"},
            {"date":"2026-12-07 13:49:25","title":"新 <em>半导体</em> 消息","content":"内容 B","mediaName":"每经","url":"https://stock.eastmoney.com/a/1.html"},
            {"date":"2026-12-07 14:00:00","title":"缺少链接","content":"内容 C","mediaName":"界面"},
            {"date":"","title":"缺少时间","content":"内容 D","mediaName":"界面","url":"https://finance.eastmoney.com/a/3.html"}
        ]}})"#;
        let items = decode_news(payload).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "新 半导体 消息");
        assert_eq!(items[0].source, "每经");
        assert_eq!(items[1].title, "旧 半导体 消息");
    }

    #[test]
    fn empty_result_is_not_an_error() {
        let payload = r#"funddesk({"code":0,"result":{}})"#;
        assert!(decode_news(payload).unwrap().is_empty());
    }

    #[test]
    fn filters_items_without_theme_terms() {
        let items = vec![
            ThemeNewsItem {
                title: "半导体设备订单增长".into(),
                source: "财联社".into(),
                published_at: "2026-12-07 10:00:00".into(),
                summary: "国内晶圆厂扩产".into(),
                url: "https://example.com/1".into(),
                tag: None,
            },
            ThemeNewsItem {
                title: "白酒消费回暖".into(),
                source: "财联社".into(),
                published_at: "2026-12-07 11:00:00".into(),
                summary: "渠道库存下降".into(),
                url: "https://example.com/2".into(),
                tag: None,
            },
        ];
        let selected = select_news(items, &["半导体", "芯片"], 10);
        assert_eq!(selected.len(), 1);
        assert_eq!(selected[0].url, "https://example.com/1");
    }

    #[test]
    fn tags_news_by_impact_category() {
        assert_eq!(impact_tag("工信部发布新规划", ""), Some("政策"));
        assert_eq!(impact_tag("硅料价格上调", ""), Some("价格"));
        assert_eq!(impact_tag("公司业绩预增", ""), Some("业绩"));
        assert_eq!(impact_tag("北向资金净流入", ""), Some("资金"));
        assert_eq!(impact_tag("机构给出买入评级", ""), Some("机构"));
        assert_eq!(impact_tag("普通公司公告", ""), None);
    }
}
