import { useEffect, useMemo, useState } from "react";
import {
  api,
  formatError,
  type BoardBackupPreview,
  type RestorePoint
} from "../../api";
import { parseHoldingsImport } from "../../holdingsImport";
import { useMobile } from "../context";
import {
  ActionRow,
  AppBar,
  Banner,
  BottomSheet,
  Button,
  Card,
  EmptyState,
  Icon,
  Page,
  SectionTitle,
  Segmented,
  Spinner
} from "../ui";
import { MOBILE_VERSION } from "./Me";
import alipayQr from "../../assets/support-alipay.jpg";
import wechatQr from "../../assets/support-wechat.jpg";
import communityQqQr from "../../assets/community-qq.jpg";
import communityWechatQr from "../../assets/community-wechat.png";

type BusyAction = "full" | "portable" | "holdings" | "template" | "";

export function DataScreen() {
  const { board, back, push, updateBoard } = useMobile();
  const [busy, setBusy] = useState<BusyAction>("");
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [preview, setPreview] = useState<BoardBackupPreview | null>(null);
  const [points, setPoints] = useState<RestorePoint[]>([]);
  const [loadingPoints, setLoadingPoints] = useState(true);
  const [restoreId, setRestoreId] = useState("");

  const loadPoints = () => {
    setLoadingPoints(true);
    api.restorePoints()
      .then(setPoints)
      .catch((reason) => setError(formatError(reason)))
      .finally(() => setLoadingPoints(false));
  };

  useEffect(loadPoints, []);

  const run = async (kind: BusyAction, action: () => Promise<void>) => {
    if (busy) return;
    setBusy(kind);
    setError("");
    setNotice("");
    try {
      await action();
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setBusy("");
    }
  };

  const chooseBackup = () => void run("full", async () => {
    setPreview(null);
    const value = await api.readBoardBackup();
    if (value) setPreview(value);
  });

  const restoreBackup = () => void run("full", async () => {
    if (!preview) return;
    updateBoard(await api.restoreBoardBackup(preview.text));
    setPreview(null);
    setNotice("看板已恢复，当前数据已写入本机。");
    loadPoints();
  });

  const restorePoint = () => void run("full", async () => {
    if (!restoreId) return;
    updateBoard(await api.restoreRestorePoint(restoreId));
    setRestoreId("");
    setNotice("恢复点已恢复。");
    loadPoints();
  });

  return (
    <Page>
      <AppBar title="数据与备份" subtitle="完整备份、便携备份和恢复点" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          {error && <Banner tone="error">{error}</Banner>}
          {notice && <Banner tone="success">{notice}</Banner>}
          <Card className="m-storage-card">
            <div>
              <span><Icon name="folder" size={18} />本机数据目录</span>
              <strong>{board.dataDir}</strong>
            </div>
            <p>Android 将数据保存在 App 沙箱。请使用恢复点、导出备份或系统文件选择器，不需要手动浏览这个路径。</p>
            <div className="m-storage-meta">
              <span>{board.counts.all} 只基金</span>
              <span>{board.counts.holding} 只持仓</span>
              <span>{board.updatedAt}</span>
            </div>
          </Card>

          <SectionTitle title="导出" hint="文件含个人持仓，分享前请确认接收人" />
          <div className="m-backup-grid">
            <button type="button" className="m-backup-card" disabled={Boolean(busy)} onClick={() => void run("full", async () => {
              if (await api.exportBoardBackup()) setNotice("完整 v4 备份已保存。");
            })}>
              <Icon name="cloud" size={24} />
              <b>完整备份 v4</b>
              <span>持仓、设置、快照和观察历史</span>
              <em>{busy === "full" ? "正在处理…" : "导出 JSON"}</em>
            </button>
            <button type="button" className="m-backup-card" disabled={Boolean(busy)} onClick={() => void run("portable", async () => {
              if (await api.exportBoardPortable()) setNotice("便携 v3 备份已保存。");
            })}>
              <Icon name="download" size={24} />
              <b>便携备份 v3</b>
              <span>持仓与设置，省略快照</span>
              <em>{busy === "portable" ? "正在处理…" : "导出 JSON"}</em>
            </button>
            <button type="button" className="m-backup-card" disabled={Boolean(busy)} onClick={() => void run("holdings", async () => {
              if (await api.exportHoldingsBackup()) setNotice("持仓 TSV 已保存。");
            })}>
              <Icon name="table" size={24} />
              <b>持仓 TSV</b>
              <span>可回到电脑端继续编辑</span>
              <em>{busy === "holdings" ? "正在处理…" : "导出表格"}</em>
            </button>
            <button type="button" className="m-backup-card" disabled={Boolean(busy)} onClick={() => void run("template", async () => {
              if (await api.saveHoldingsImportTemplate()) setNotice("AI 持仓导入模板已保存。");
            })}>
              <Icon name="guide" size={24} />
              <b>AI 导入模板</b>
              <span>配合支付宝/天天基金截图</span>
              <em>{busy === "template" ? "正在处理…" : "导出 TXT"}</em>
            </button>
          </div>

          <SectionTitle title="导入与恢复" />
          <div className="m-settings-group">
            <ActionRow icon="upload" title="导入持仓文本 / TSV" subtitle="新增或补齐同代码持仓" onClick={() => push({ kind: "import" })} />
            <ActionRow icon="folder" title="选择完整备份并预览" subtitle="电脑端导出的 v4 / v3 JSON" onClick={chooseBackup} />
          </div>

          {preview && (
            <Card className="m-restore-preview">
              <SectionTitle title="恢复预览" hint="确认后会替换看板" />
              <div className="m-restore-stats">
                <div><span>备份基金</span><b>{preview.funds} 只</b></div>
                <div><span>当前基金</span><b>{board.counts.all} 只</b></div>
                <div><span>设置</span><b>{preview.includesSettings ? "覆盖" : "保留"}</b></div>
                <div><span>快照</span><b>{preview.includesSnapshots ? "恢复" : "无"}</b></div>
              </div>
              <Banner tone="warn">恢复前会先保存当前看板的恢复点。请确认文件来自可信来源。</Banner>
              <div className="m-button-row">
                <Button onClick={() => setPreview(null)}>取消</Button>
                <Button variant="primary" disabled={Boolean(busy)} onClick={restoreBackup}>确认覆盖并恢复</Button>
              </div>
            </Card>
          )}

          <SectionTitle title="恢复点" hint={`${points.length} 个`} action={
            <button type="button" className="m-text-link" onClick={loadPoints}>刷新</button>
          } />
          {loadingPoints && <Spinner label="正在读取恢复点…" />}
          {!loadingPoints && points.length === 0 && (
            <EmptyState icon="lock" title="还没有恢复点" body="每次恢复备份或恢复点前，应用会自动保存当前看板。" />
          )}
          <div className="m-restore-point-list">
            {points.map((point) => (
              <button type="button" key={point.id} className="m-restore-point" onClick={() => setRestoreId(point.id)}>
                <span className="m-restore-icon"><Icon name="lock" size={18} /></span>
                <span><b>{point.createdAt}</b><small>{point.funds} 只基金 · 恢复前自动生成的快照</small></span>
                <Icon name="next" size={16} />
              </button>
            ))}
          </div>
          <Banner icon="info">完整备份可在电脑与 Android 间互导；便携备份只保留持仓和设置，不包含快照与观察历史序列。</Banner>
        </div>
      </div>

      <BottomSheet
        open={Boolean(restoreId)}
        onClose={() => setRestoreId("")}
        title="恢复恢复点？"
        subtitle={points.find((point) => point.id === restoreId)?.createdAt}
      >
        <Banner tone="warn">当前看板会先自动保存为新恢复点，然后用所选恢复点替换。</Banner>
        <div className="m-button-row">
          <Button onClick={() => setRestoreId("")}>取消</Button>
          <Button variant="primary" disabled={Boolean(busy)} onClick={restorePoint}>确认恢复</Button>
        </div>
      </BottomSheet>
    </Page>
  );
}

export function ImportScreen() {
  const { board, back, updateBoard, toast } = useMobile();
  const [text, setText] = useState("");
  const [preview, setPreview] = useState<ReturnType<typeof parseHoldingsImport>>();
  const [overwrite, setOverwrite] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const existing = useMemo(() => new Map(board.rows.map((row) => [row.code, row])), [board.rows]);
  const existingCount = preview?.rows.filter((row) => existing.has(row.code)).length ?? 0;

  const parse = () => {
    setError("");
    setPreview(parseHoldingsImport(text));
  };

  const loadFile = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const value = await api.readHoldingsImportFile();
      if (value == null) return;
      setText(value);
      setPreview(parseHoldingsImport(value));
      setOverwrite(false);
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  const confirm = async () => {
    if (!preview || preview.errors.length || busy) return;
    setBusy(true);
    setError("");
    try {
      const result = await api.importHoldings(preview.rows, existingCount > 0 && overwrite);
      updateBoard(result.board);
      toast(`新增 ${result.report.added} 只，更新 ${result.report.updated} 只`);
      back();
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Page>
      <AppBar title="导入持仓" subtitle="TSV 文本或 AI 生成表格" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <Banner icon="info">表头必须为：基金代码、基金名称、持有份额、每份成本。字段用 Tab 分隔，缺失项填“-”。</Banner>
          <div className="m-button-row">
            <Button icon="folder" disabled={busy} onClick={() => void loadFile()}>选择持仓文件</Button>
            <Button icon="guide" disabled={busy} onClick={() => void api.saveHoldingsImportTemplate().then((saved) => {
              if (saved) toast("导入模板已保存");
            }).catch((reason) => setError(formatError(reason)))}>保存模板</Button>
          </div>
          <Card>
            <SectionTitle title="粘贴持仓文本" hint="也可从聊天记录直接粘贴" />
            <textarea
              className="m-import-textarea"
              spellCheck={false}
              value={text}
              onChange={(event) => { setText(event.target.value); setPreview(undefined); }}
              placeholder={"基金代码\t基金名称\t持有份额\t每份成本\n005693\t广发中证军工ETF联接C\t10000.00\t0.9500"}
            />
            <Button variant="primary" block disabled={!text.trim() || busy} onClick={parse}>预览持仓</Button>
          </Card>
          {error && <Banner tone="error">{error}</Banner>}
          {preview && preview.errors.length > 0 && (
            <Card className="m-import-errors">
              <SectionTitle title={`发现 ${preview.errors.length} 处格式问题`} />
              <ul>{preview.errors.slice(0, 30).map((message) => <li key={message}>{message}</li>)}</ul>
              {preview.errors.length > 30 && <p>仅显示前 30 处。</p>}
            </Card>
          )}
          {preview && preview.errors.length === 0 && (
            <Card>
              <SectionTitle title="导入预览" hint={`${preview.rows.length} 只 · 已有 ${existingCount} 只`} />
              <div className="m-import-preview">
                <div className="m-import-preview-head"><span>基金</span><span>导入份额</span><span>导入成本</span><span>当前</span></div>
                {preview.rows.map((row) => {
                  const current = existing.get(row.code);
                  return (
                    <div className="m-import-preview-row" key={row.code}>
                      <span><b>{current?.name ?? row.name ?? row.code}</b><small>{row.code}</small></span>
                      <span>{row.shares ?? "—"}</span>
                      <span>{row.cost ?? "—"}</span>
                      <span>{current ? `${current.shares ?? "—"} / ${current.cost ?? "—"}` : "新增"}</span>
                    </div>
                  );
                })}
              </div>
              {existingCount > 0 && (
                <label className="m-check-row">
                  <input type="checkbox" checked={overwrite} onChange={(event) => setOverwrite(event.target.checked)} />
                  <span><b>覆盖已有份额和成本</b><small>默认只补齐空白字段；同基金多平台持有请先自行合并后导入。</small></span>
                </label>
              )}
              <Button variant="primary" block disabled={busy} onClick={() => void confirm()}>
                {busy ? "正在导入…" : "确认导入持仓"}
              </Button>
            </Card>
          )}
        </div>
      </div>
    </Page>
  );
}

export function AppearanceScreen() {
  const { board, back, updateBoard, toast } = useMobile();
  const [theme, setTheme] = useState(board.settings.theme);
  const [interval, setIntervalValue] = useState(board.settings.refreshInterval);
  const [busy, setBusy] = useState(false);

  const save = async () => {
    if (busy) return;
    setBusy(true);
    try {
      updateBoard(await api.saveSettings(theme, interval));
      toast("外观与刷新设置已保存");
      back();
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Page>
      <AppBar title="外观与刷新" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <Card>
            <SectionTitle title="外观主题" hint="跟随系统会使用手机当前深浅色" />
            <Segmented
              value={theme}
              options={[
                { value: "system", label: "跟随系统" },
                { value: "light", label: "浅色" },
                { value: "dark", label: "深色" }
              ]}
              onChange={setTheme}
            />
            <div className={`m-theme-preview ${theme === "dark" ? "dark" : ""}`}>
              <div className="m-theme-preview-bar" />
              <div className="m-theme-preview-card"><span /><b /><em /></div>
              <div className="m-theme-preview-card"><span /><b /><em /></div>
            </div>
          </Card>
          <Card>
            <SectionTitle title="前台刷新间隔" hint="只在 App 可见时刷新" />
            <div className="m-interval-grid">
              {[5, 10, 30, 60].map((seconds) => (
                <button type="button" key={seconds} className={interval === seconds ? "active" : ""} onClick={() => setIntervalValue(seconds)}>
                  <b>{seconds}</b><span>秒</span>
                </button>
              ))}
            </div>
            <Banner icon="timer">Android 后台会暂停刷新；回到前台后立即补拉一次。弱网时会保留上次数据并显示时间。</Banner>
          </Card>
          <Button variant="primary" block disabled={busy} onClick={() => void save()}>{busy ? "正在保存…" : "保存设置"}</Button>
        </div>
      </div>
    </Page>
  );
}

type LatestRelease = { tag_name?: string; html_url?: string; name?: string };

export function AboutScreen() {
  const { back, push, toast } = useMobile();
  const [checking, setChecking] = useState(false);
  const [release, setRelease] = useState<LatestRelease | null>(null);
  const [error, setError] = useState("");

  const check = async () => {
    setChecking(true);
    setError("");
    try {
      const response = await fetch("https://api.github.com/repos/JazZ301/FundDesk/releases/latest", {
        headers: { Accept: "application/vnd.github+json" }
      });
      if (!response.ok) throw new Error(`更新服务返回 ${response.status}`);
      setRelease(await response.json() as LatestRelease);
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setChecking(false);
    }
  };

  const copy = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      toast("下载地址已复制");
    } catch {
      toast(text);
    }
  };

  const latestTag = release?.tag_name?.replace(/^v/, "");
  const mobileComparable = MOBILE_VERSION.replace(/\.0$/, "");
  const updateAvailable = latestTag != null && latestTag !== mobileComparable && latestTag < "1.0";

  return (
    <Page>
      <AppBar title="关于与更新" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <Card className="m-about-card">
            <div className="m-about-mark"><Icon name="dashboard" size={30} /></div>
            <h2>基金看板 Android</h2>
            <p>版本 {MOBILE_VERSION} · Tauri 2 + Rust 内核</p>
            <span>本地持仓管理 · 公开行情展示 · 不连接交易账户</span>
          </Card>
          <Card>
            <SectionTitle title="检查更新" hint="从 GitHub Releases 获取版本信息" />
            {release ? (
              <div className="m-update-result">
                <div><span>最新公开版本</span><b>{release.tag_name ?? "—"}</b></div>
                <p>{release.name ?? "FundDesk 发布"}</p>
                <Banner tone={updateAvailable ? "warn" : "success"}>
                  {updateAvailable
                    ? "发现更新的桌面版记录。Android 版本号独立，请以本页版本和实际安装包为准。"
                    : "当前 Android 版为独立版本线，未发现需要覆盖安装的 Android 包。"}
                </Banner>
                <div className="m-button-row">
                  <Button icon="copy" onClick={() => void copy(release.html_url ?? "https://github.com/JazZ301/FundDesk/releases")}>复制发布页地址</Button>
                </div>
              </div>
            ) : (
              <p className="m-chart-note">检查更新只读取公开发布信息，不上传设备信息或持仓。Android 安装包需通过系统安装器确认。</p>
            )}
            {error && <Banner tone="warn">{error}</Banner>}
            <Button variant="primary" block disabled={checking} onClick={() => void check()}>
              {checking ? "正在检查…" : "检查更新"}
            </Button>
          </Card>
          <div className="m-settings-group">
            <ActionRow icon="shield" title="免责声明与数据来源" onClick={() => push({ kind: "disclaimer" })} />
            <ActionRow icon="guide" title="应用版本说明" subtitle="Android 首发 v1.1.0" value="查看" />
          </div>
          <p className="m-about-foot">FundDesk 是本地基金记账与公开行情展示工具，不提供交易、开户、荐股或收益承诺。</p>
        </div>
      </div>
    </Page>
  );
}

export function DisclaimerScreen() {
  const { back } = useMobile();
  return (
    <Page>
      <AppBar title="免责声明" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container m-prose">
          <h2>仅供学习研究</h2>
          <p>基金看板是本地持仓记录和公开数据展示工具，不构成投资建议，不提供交易、开户、申购赎回、荐股、代客理财或收益承诺。</p>
          <h2>行情与估值</h2>
          <p>净值、盘中估算、指数、期货、板块与资金流来自公开接口，可能延迟、缺失或出现错误。盘中估算不是官方净值，也不能作为成交依据。</p>
          <h2>本地数据</h2>
          <p>持仓和设置只保存在本机，不上传账号或持仓。导出备份、图片和分享文件可能包含个人持仓信息，请自行确认接收对象。</p>
          <h2>投资风险</h2>
          <p>基金和期货均存在本金损失风险。历史表现、温度、MACD 适配度和红利估值不预示未来收益，任何操作决定均由用户自行承担。</p>
          <h2>数据来源与商标</h2>
          <p>公开数据来源包括东方财富、天天基金、新浪财经、腾讯、中证指数有限公司等。相关名称和商标归各自权利人所有。</p>
          <p className="m-chart-note">如数据来源、展示许可或接口条件发生变化，应用可能调整、暂停相关展示功能。</p>
        </div>
      </div>
    </Page>
  );
}

export function CommunityScreen() {
  const { back, toast } = useMobile();
  const [channel, setChannel] = useState<"qq" | "wechat">("qq");
  const data = channel === "qq"
    ? { label: "QQ 群号", value: "1136019309", image: communityQqQr, title: "基金看板交流群", hint: "也可以在 QQ「找群」中搜索群号。" }
    : { label: "微信号", value: "jzq301", image: communityWechatQr, title: "微信交流", hint: "添加好友后会邀请你进群。" };

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(data.value);
      toast(`已复制${data.label} ${data.value}`);
    } catch {
      toast(`${data.label}：${data.value}`);
    }
  };

  return (
    <Page>
      <AppBar title="加入社群" subtitle="交流使用体验、反馈问题和提出建议" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <Segmented
            value={channel}
            options={[{ value: "qq", label: "QQ 群" }, { value: "wechat", label: "微信" }]}
            onChange={setChannel}
          />
          <Card className="m-qr-card">
            <img src={data.image} alt={`${data.title}二维码`} />
            <div>
              <b>{data.title}</b>
              <span>{data.label}</span>
              <strong>{data.value}</strong>
              <Button icon="copy" onClick={() => void copy()}>复制{data.label}</Button>
            </div>
          </Card>
          <p className="m-chart-note">{data.hint} 手机不能直接识别自己屏幕上的二维码，可保存图片后从相册识别。</p>
          <Banner icon="info">社群只用于使用交流和问题反馈，不提供荐股、代客理财或交易服务。</Banner>
          <Button icon="download" block onClick={() => {
            const link = document.createElement("a");
            link.href = data.image;
            link.download = `${data.title}.png`;
            link.click();
          }}>保存二维码图片</Button>
        </div>
      </div>
    </Page>
  );
}

export function SupportScreen() {
  const { back } = useMobile();
  return (
    <Page>
      <AppBar title="支持开发" subtitle="自愿赞赏 · 不解锁功能 · 不影响更新" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <Card className="m-qr-card">
            <img src={wechatQr} alt="微信赞赏码" />
            <div><b>微信赞赏</b><span>打开微信扫一扫，或在相册中识别</span><strong>请核对收款人</strong></div>
          </Card>
          <Card className="m-qr-card">
            <img src={alipayQr} alt="支付宝赞赏码" />
            <div><b>支付宝赞赏</b><span>打开支付宝扫一扫，或在相册中识别</span><strong>支付前确认收款人</strong></div>
          </Card>
          <Banner icon="heart">赞赏完全自愿，不会收集支付信息，也不会解锁额外功能或影响数据与更新。</Banner>
        </div>
      </div>
    </Page>
  );
}

export function GuideScreen() {
  const { back, push } = useMobile();
  const steps = [
    ["01", "添加基金", "搜索代码或名称，选择是否加入 MACD / 红利观察。加入观察后需要联网计算。"],
    ["02", "填写持仓", "持有份额 × 最新净值得到金额；每份成本用于计算持有收益，不是总成本。"],
    ["03", "理解盘中估算", "估算不是官方净值。ETF 联接优先按目标 ETF 传导，其他基金按公开估值源计算。"],
    ["04", "批量导入", "从支付宝、天天基金截取持仓，用 AI 按四列模板生成 TSV；确认预览后再导入。"],
    ["05", "电脑互通", "电脑导出完整 v4 备份，Android 选择文件恢复；Android 导出的备份也可回到电脑。"],
    ["06", "刷新与弱网", "仅在前台按设置间隔刷新。回前台会补拉一次；失败时保留上次数据和时间。"]
  ];
  return (
    <Page>
      <AppBar title="使用向导" subtitle="六步理解 FundDesk Android" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          {steps.map(([index, title, body]) => (
            <Card className="m-guide-step" key={index}>
              <span>{index}</span>
              <div><b>{title}</b><p>{body}</p></div>
            </Card>
          ))}
          <div className="m-button-row">
            <Button variant="primary" onClick={() => push({ kind: "add-fund" })}>添加第一只基金</Button>
            <Button onClick={() => push({ kind: "data" })}>数据与备份</Button>
          </div>
        </div>
      </div>
    </Page>
  );
}

export function WidgetScreen() {
  const { back, board, indices } = useMobile();
  const shanghai = indices.quotes.find((quote) => quote.index === "sh000001");
  return (
    <Page>
      <AppBar title="桌面小组件" subtitle="PC 菜单栏的 Android 等价入口" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <section className="m-widget-preview">
            <div className="m-widget-head"><b><Icon name="dashboard" size={15} />基金看板</b><span>上证</span></div>
            <strong>{shanghai ? shanghai.value.toFixed(2) : "—"}</strong>
            <div>
              <span>涨跌 <b className={shanghai ? (shanghai.rate > 0 ? "up" : shanghai.rate < 0 ? "down" : "") : ""}>{shanghai ? `${shanghai.rate > 0 ? "+" : ""}${shanghai.rate.toFixed(2)}%` : "—"}</b></span>
              <span>当日收益 <b>{board.summary.dayProfit == null ? "—" : `¥${board.summary.dayProfit > 0 ? "+" : ""}${board.summary.dayProfit.toFixed(2)}`}</b></span>
            </div>
            <small>{shanghai?.timestamp.slice(5, 16) ?? "等待行情"} · 系统刷新受 Android 电量策略限制</small>
          </section>
          <Banner icon="widget">PC 菜单栏常驻无法在 Android 等价实现。首版小组件展示上证点数、涨跌幅和当日收益，不承诺秒级实时。</Banner>
          <Card>
            <SectionTitle title="使用方式" />
            <ol className="m-widget-steps">
              <li>在 Android 桌面长按空白处。</li>
              <li>选择「小组件」或「卡片」。</li>
              <li>找到「基金看板」并拖到桌面。</li>
              <li>在 App 内刷新后，小组件会在系统下次允许刷新时更新。</li>
            </ol>
          </Card>
          <Banner tone="warn">如果系统没有显示小组件，请确认安装的是支持小组件的最新 Android 包，并允许后台刷新。</Banner>
        </div>
      </div>
    </Page>
  );
}
