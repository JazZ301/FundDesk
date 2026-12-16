import { useEffect, useMemo, useRef, useState } from "react";
import {
  ApiError,
  api,
  authApi,
  formatError,
  isNative,
  type BoardBackupPreview,
  type CloudBackup,
  type RestorePoint
} from "../../api";
import { parseHoldingsImport } from "../../holdingsImport";
import {
  APP_SHARE_BODY,
  APP_SHARE_COPY,
  APP_SHARE_TITLE,
  APP_SHARE_URL,
  copyTextToClipboard,
  shareApp,
  systemShareSupported
} from "../../appShare";
import { useOptionalAuth } from "../auth";
import {
  formatCloudBytes,
  formatCloudTime,
  restoreCloudBackup,
  restoreCloudLatest,
  syncToCloud
} from "../cloudSync";
import { clearDraft } from "../cache";
import { formatCleanupReport } from "../../cleanup";
import { useMobile } from "../context";
import { MOBILE_REFRESH_SECONDS } from "../config";
import { RELEASE_NOTES, RELEASE_NOTES_TAG, WEB_RELEASE_NOTES } from "../releaseNotes";
import {
  applyMobileTheme,
  normalizeMobileTheme,
  resolveMobileTheme,
  storeMobileTheme,
  systemPrefersDark
} from "../theme";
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
import { MOBILE_VERSION, WEB_BUILD } from "./Me";
import alipayQr from "../../assets/support-alipay.jpg";
import wechatQr from "../../assets/support-wechat.jpg";
import communityQqQr from "../../assets/community-qq.webp";
import communityWechatQr from "../../assets/community-wechat.webp";
import { formatCommunityQrExpiry } from "../../communityQr";
import { useCommunityQr } from "../../useCommunityQr";

type BusyAction =
  | "full"
  | "portable"
  | "holdings"
  | "template"
  | "sync"
  | "latest"
  | "cloud"
  | "cleanup"
  | "log"
  | "";

export function DataScreen() {
  const {
    board,
    back,
    push,
    updateBoard,
    toast,
    syncNoticeVersion,
    draftRecoveryPending
  } = useMobile();
  const auth = useOptionalAuth();
  const [busy, setBusy] = useState<BusyAction>("");
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [storageNotice, setStorageNotice] = useState("");
  const [logText, setLogText] = useState("");
  const [logOpen, setLogOpen] = useState(false);
  const [preview, setPreview] = useState<BoardBackupPreview | null>(null);
  const [points, setPoints] = useState<RestorePoint[]>([]);
  const [loadingPoints, setLoadingPoints] = useState(true);
  const [pointsFailed, setPointsFailed] = useState(false);
  const [restoreId, setRestoreId] = useState("");
  const [cloudBackups, setCloudBackups] = useState<CloudBackup[]>([]);
  const [loadingCloud, setLoadingCloud] = useState(!isNative && Boolean(auth));
  const [cloudFailed, setCloudFailed] = useState(false);
  const [cloudRestoreVersion, setCloudRestoreVersion] = useState<number | null>(null);

  const loadPoints = () => {
    setLoadingPoints(true);
    setPointsFailed(false);
    api.restorePoints()
      .then(setPoints)
      .catch(() => setPointsFailed(true))
      .finally(() => setLoadingPoints(false));
  };

  const loadCloudBackups = () => {
    if (isNative || !auth) {
      setCloudBackups([]);
      setCloudFailed(false);
      setLoadingCloud(false);
      return;
    }
    setLoadingCloud(true);
    setCloudFailed(false);
    authApi.syncSnapshots()
      .then((result) => setCloudBackups(result.snapshots))
      .catch(() => setCloudFailed(true))
      .finally(() => setLoadingCloud(false));
  };

  useEffect(() => {
    loadPoints();
  }, [isNative]);

  useEffect(() => {
    loadCloudBackups();
  }, [isNative, auth?.user.id, syncNoticeVersion]);

  // 列表里的最大版本才是云端最新版本；登录时的版本号可能被其他设备超越。
  const latestCloudVersion = cloudBackups.reduce(
    (latest, backup) => Math.max(latest, backup.version),
    0
  );
  const hasNewerCloudVersion = latestCloudVersion > (auth?.sync.version ?? 0);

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

  const requireNoDraft = () => {
    if (!draftRecoveryPending) return true;
    setError("本机有未同步草稿待处理。请先到「我的 → 账号与同步」处理，再同步或恢复。");
    return false;
  };

  const chooseBackup = () => void run("full", async () => {
    setPreview(null);
    const value = await api.readBoardBackup();
    if (value) setPreview(value);
  });

  const finishWorkspaceRestore = (label: string) => {
    // 恢复后的工作区以服务端当前状态为准，不能把恢复前的浏览器草稿再写回去。
    if (!isNative && auth) clearDraft(auth.user.id);
    setNotice(isNative
      ? `${label}已恢复到当前工作区。`
      : `${label}已恢复到当前工作区，尚未保存到云端。请点击「同步到云端」。`);
  };

  const restoreBackup = () => void run("full", async () => {
    if (!preview) return;
    if (!requireNoDraft()) return;
    updateBoard(await api.restoreBoardBackup(preview.text));
    setPreview(null);
    loadPoints();
    finishWorkspaceRestore("文件备份");
  });

  const restorePoint = () => void run("full", async () => {
    if (!restoreId) return;
    if (!requireNoDraft()) return;
    updateBoard(await api.restoreRestorePoint(restoreId));
    setRestoreId("");
    loadPoints();
    finishWorkspaceRestore("恢复前备份");
  });

  const syncNow = () => void run("sync", async () => {
    if (!auth) return;
    if (!requireNoDraft()) return;
    try {
      const result = await syncToCloud(auth);
      setNotice(`已保存到云端，版本 ${result.sync.version}。`);
    } catch (reason) {
      if (reason instanceof ApiError && reason.status === 409) {
        setError(formatError(reason));
        if (!window.confirm(
          "云端已有更新。继续会用当前工作区生成新的云端版本，旧版本仍保留在云端备份中。确定覆盖吗？"
        )) {
          return;
        }
        const result = await syncToCloud(auth, true);
        setError("");
        setNotice(`已保存到云端，版本 ${result.sync.version}。`);
        return;
      }
      throw reason;
    }
  });

  const restoreLatest = () => void run("latest", async () => {
    if (!auth || Math.max(auth.sync.version, latestCloudVersion) === 0) return;
    if (!requireNoDraft()) return;
    if (!window.confirm("用云端最新版覆盖当前工作区？当前工作区有数据时会先保存恢复前备份。")) {
      return;
    }
    const result = await restoreCloudLatest(auth);
    updateBoard(result.board);
    setNotice(`已恢复到云端最新版 ${result.sync.version}。`);
    loadPoints();
  });

  const restoreCloudPoint = () => void run("cloud", async () => {
    if (!auth || cloudRestoreVersion == null) return;
    if (!requireNoDraft()) return;
    const result = await restoreCloudBackup(auth, cloudRestoreVersion);
    updateBoard(result.board);
    setCloudRestoreVersion(null);
    setNotice(
      `已恢复云端版本 ${result.restoredVersion}，并保存为新版本 ${result.savedVersion}。`
    );
    loadPoints();
  });

  return (
    <Page>
      <AppBar title="数据与备份" subtitle="备份、导入与恢复" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          {error && <Banner tone="error">{error}</Banner>}
          {notice && <Banner tone="success">{notice}</Banner>}
          {auth && !isNative ? (
            <Card className="m-account-card">
              <div className="m-account-head">
                <span className="m-account-icon"><Icon name="cloud" size={18} /></span>
                <div>
                  <strong>{auth.user.phoneMasked}</strong>
                  <small>{auth.offline ? "当前离线，无法同步" : "手机号账号 · 云端数据"}</small>
                </div>
                <span className={`m-sync-state ${auth.sync.dirty || auth.sync.version === 0 ? "dirty" : "clean"}`}>
                  {auth.sync.dirty || auth.sync.version === 0 ? "未同步" : "已同步"}
                </span>
              </div>
              <div className="m-sync-meta">
                <span>云端版本 {auth.sync.version || "—"}</span>
                <span>最后同步 {formatCloudTime(auth.sync.syncedAt)}</span>
              </div>
              {hasNewerCloudVersion && (
                <Banner tone="warn">
                  另一台设备已同步到版本 {latestCloudVersion}，当前工作区基于版本 {auth.sync.version || "—"}。先恢复云端最新版，或确认后用当前工作区覆盖。
                </Banner>
              )}
              {draftRecoveryPending && (
                <Banner tone="warn">
                  本机有未同步草稿待处理。请先到「我的 → 账号与同步」处理，再同步或恢复，避免先上传旧工作区。
                </Banner>
              )}
              <p className="m-sync-note">
                {auth.sync.dirty || auth.sync.version === 0
                  ? "当前工作区有修改尚未保存到云端。"
                  : "当前工作区已与云端同步。"}
                恢复文件或恢复前备份后，请点击「同步到云端」。
              </p>
              <div className="m-button-row">
                <Button
                  variant="primary"
                  disabled={Boolean(busy) || auth.syncBusy || auth.offline || draftRecoveryPending}
                  onClick={syncNow}
                >
                  {draftRecoveryPending
                    ? "先处理草稿"
                    : busy === "sync" || auth.syncBusy
                      ? "正在同步…"
                      : "同步到云端"}
                </Button>
                <Button
                  disabled={Boolean(busy) || auth.syncBusy || auth.offline || draftRecoveryPending || Math.max(auth.sync.version, latestCloudVersion) === 0}
                  onClick={restoreLatest}
                >
                  {busy === "latest" ? "正在恢复…" : "恢复云端最新版"}
                </Button>
              </div>
            </Card>
          ) : (
            <Card className="m-storage-card">
              <div>
                <span><Icon name="folder" size={18} />本机数据</span>
                <strong>自动保存在 App 私有目录</strong>
              </div>
              <p>数据不会上传账号。可使用导出文件迁移，恢复前会自动保存当前工作区。</p>
              <div className="m-storage-meta">
                <span>{board.counts.all} 只基金</span>
                <span>{board.counts.holding} 只持仓</span>
                <span>{board.updatedAt}</span>
              </div>
            </Card>
          )}

          <SectionTitle title="存储清理" hint="只清理无用文件" />
          <Card className="m-storage-card">
            <p>清理残留临时文件、超过 30 天的研究缓存和过大的应用日志。不会删除持仓、看板、备份文件、恢复点或数据源设置。</p>
            <div className="m-storage-meta">
              <Button
                disabled={Boolean(busy)}
                onClick={() => void run("cleanup", async () => {
                  setStorageNotice("");
                  const report = await api.cleanupUselessFiles();
                  setStorageNotice(formatCleanupReport(report));
                })}
              >
                {busy === "cleanup" ? "正在清理…" : "清理无用文件"}
              </Button>
              <Button
                disabled={Boolean(busy)}
                onClick={() => void run("log", async () => {
                  const text = (await api.readFrontendLog()).trim();
                  if (!text) {
                    setStorageNotice("暂无错误记录。");
                    return;
                  }
                  setStorageNotice("");
                  setLogText(text);
                  setLogOpen(true);
                })}
              >
                {busy === "log" ? "正在读取…" : "查看错误日志"}
              </Button>
            </div>
            {storageNotice && <p className="m-storage-result" role="status">{storageNotice}</p>}
          </Card>

          {auth && !isNative && (
            <>
              <SectionTitle
                title="云端备份"
                hint={loadingCloud
                  ? "保留最近 10 个"
                  : cloudFailed && cloudBackups.length === 0
                    ? "数量未知 · 保留最近 10 个"
                    : `${cloudBackups.length} 个 · 保留最近 10 个`}
                action={
                  <button type="button" className="m-text-link" onClick={loadCloudBackups}>刷新</button>
                }
              />
              {loadingCloud && <Spinner label="正在读取云端备份…" />}
              {!loadingCloud && cloudFailed && cloudBackups.length === 0 && (
                <EmptyState
                  icon="warning"
                  title="云端备份读取失败"
                  body="当前无法确认账号里有哪些云端备份。请检查网络后点击「刷新」重试。"
                >
                  <Button onClick={loadCloudBackups}>重新读取</Button>
                </EmptyState>
              )}
              {!loadingCloud && cloudFailed && cloudBackups.length > 0 && (
                <Banner tone="warn">刷新失败，下面仍是上次读取到的云端备份。请检查网络后重试。</Banner>
              )}
              {!loadingCloud && !cloudFailed && cloudBackups.length === 0 && (
                <EmptyState
                  icon="cloud"
                  title="还没有云端备份"
                  body="点击上方「同步到云端」后，会在这里保留最近 10 个版本。"
                />
              )}
              <div className="m-restore-point-list">
                {cloudBackups.map((backup) => (
                  <button
                    type="button"
                    key={backup.version}
                    className="m-restore-point"
                    onClick={() => setCloudRestoreVersion(backup.version)}
                  >
                    <span className="m-restore-icon"><Icon name="cloud" size={18} /></span>
                    <span>
                      <b>版本 {backup.version}{backup.version === latestCloudVersion ? " · 最新" : ""}</b>
                      <small>{backup.createdAt} · {formatCloudBytes(backup.bytes)}</small>
                    </span>
                    <Icon name="next" size={16} />
                  </button>
                ))}
              </div>
              {cloudBackups.length >= 10 && (
                <Banner tone="warn">云端备份已达 10 个上限；继续同步会自动删除最旧的版本，只保留最近 10 个。</Banner>
              )}
              <Banner icon="info">云端备份随账号保存，最多保留最近 10 个版本；超过后会自动删除最旧版本，恢复旧版本也会生成一个新版本，不会丢掉当前数据。</Banner>
            </>
          )}

          <SectionTitle title="导出" hint="文件含个人持仓，分享前请确认接收人" />
          <div className="m-backup-grid">
            <button type="button" className="m-backup-card" disabled={Boolean(busy)} onClick={() => void run("full", async () => {
              if (await api.exportBoardBackup()) setNotice("完整备份已保存。");
            })}>
              <Icon name="folder" size={24} />
              <b>完整备份</b>
              <span>持仓、设置、净值记录和观察历史</span>
              <em>{busy === "full" ? "正在处理…" : "导出文件"}</em>
            </button>
            <button type="button" className="m-backup-card" disabled={Boolean(busy)} onClick={() => void run("portable", async () => {
              if (await api.exportBoardPortable()) setNotice("便携备份已保存。");
            })}>
              <Icon name="download" size={24} />
              <b>便携备份</b>
              <span>只保留持仓与设置，不含历史记录</span>
              <em>{busy === "portable" ? "正在处理…" : "导出文件"}</em>
            </button>
            <button type="button" className="m-backup-card" disabled={Boolean(busy)} onClick={() => void run("holdings", async () => {
              if (await api.exportHoldingsBackup()) setNotice("持仓表格已保存。");
            })}>
              <Icon name="table" size={24} />
              <b>持仓表格</b>
              <span>可回到电脑端继续编辑</span>
              <em>{busy === "holdings" ? "正在处理…" : "导出表格"}</em>
            </button>
            <button type="button" className="m-backup-card" disabled={Boolean(busy)} onClick={() => void run("template", async () => {
              if (await api.copyHoldingsImportTemplate()) setNotice("AI 导入模板已复制，可直接粘贴给豆包等 AI。");
            })}>
              <Icon name="guide" size={24} />
              <b>AI 导入模板</b>
              <span>复制提示词，配合支付宝/天天基金截图</span>
              <em>{busy === "template" ? "正在处理…" : "复制到剪贴板"}</em>
            </button>
          </div>

          <SectionTitle title="导入与恢复" />
          <div className="m-settings-group">
            <ActionRow icon="upload" title="粘贴或导入持仓表格" subtitle="新增或补齐同代码持仓" onClick={() => push({ kind: "import" })} />
            <ActionRow
              icon="folder"
              title="选择备份文件并预览"
              subtitle={isNative ? "支持电脑端导出的备份" : "支持电脑端导出的备份，恢复后需同步到云端"}
              onClick={chooseBackup}
            />
          </div>

          {preview && (
            <Card className="m-restore-preview">
              <SectionTitle
                title="恢复预览"
                hint={isNative ? "确认后会替换看板" : "确认后会替换工作区，需再同步到云端"}
              />
              <div className="m-restore-stats">
                <div><span>备份基金</span><b>{preview.funds} 只</b></div>
                <div><span>当前基金</span><b>{board.counts.all} 只</b></div>
                <div><span>设置</span><b>{preview.includesSettings ? "覆盖" : "保留"}</b></div>
                <div><span>净值记录</span><b>{preview.includesSnapshots ? "恢复" : "无"}</b></div>
              </div>
              <Banner tone="warn">当前看板有数据时，恢复前会先保存一份恢复前备份。请确认文件来自可信来源。</Banner>
              <div className="m-button-row">
                <Button onClick={() => setPreview(null)}>取消</Button>
                <Button variant="primary" disabled={Boolean(busy) || draftRecoveryPending} onClick={restoreBackup}>确认覆盖并恢复</Button>
              </div>
            </Card>
          )}

          <SectionTitle title="恢复前备份" hint={loadingPoints
            ? "保留最近 20 个"
            : pointsFailed && points.length === 0
              ? "数量未知 · 保留最近 20 个"
              : `${points.length} 个 · 保留最近 20 个`} action={
            <button type="button" className="m-text-link" onClick={loadPoints}>刷新</button>
          } />
          {loadingPoints && <Spinner label="正在读取恢复前备份…" />}
          {!loadingPoints && pointsFailed && points.length === 0 && (
            <EmptyState
              icon="warning"
              title="恢复前备份读取失败"
              body="当前无法确认有哪些恢复前备份。请检查网络后点击「刷新」重试。"
            >
              <Button onClick={loadPoints}>重新读取</Button>
            </EmptyState>
          )}
          {!loadingPoints && pointsFailed && points.length > 0 && (
            <Banner tone="warn">刷新失败，下面仍是上次读取到的恢复前备份。请检查网络后重试。</Banner>
          )}
          {!loadingPoints && !pointsFailed && points.length === 0 && (
            <EmptyState icon="lock" title="还没有恢复前备份" body="在恢复文件、云端备份或恢复前备份前，会先保存当前工作区。" />
          )}
          <div className="m-restore-point-list">
            {points.map((point) => (
              <button type="button" key={point.id} className="m-restore-point" onClick={() => setRestoreId(point.id)}>
                <span className="m-restore-icon"><Icon name="lock" size={18} /></span>
                <span><b>{point.createdAt}</b><small>{point.funds} 只基金 · 操作前自动保存</small></span>
                <Icon name="next" size={16} />
              </button>
            ))}
          </div>
          <Banner icon="info">完整备份可在电脑与手机网页版间互导；便携备份只保留持仓和设置，不包含历史记录与观察序列。</Banner>
        </div>
      </div>

      <BottomSheet
        open={Boolean(restoreId)}
        onClose={() => setRestoreId("")}
        title="恢复这份备份？"
        subtitle={points.find((point) => point.id === restoreId)?.createdAt}
      >
        <Banner tone="warn">当前看板有数据时会先保存一份新的恢复前备份，然后用所选备份替换。</Banner>
        <div className="m-button-row">
          <Button onClick={() => setRestoreId("")}>取消</Button>
          <Button variant="primary" disabled={Boolean(busy) || draftRecoveryPending} onClick={restorePoint}>确认恢复</Button>
        </div>
      </BottomSheet>

      <BottomSheet
        open={logOpen}
        onClose={() => setLogOpen(false)}
        title="最近错误日志"
        subtitle="最近 16 KB，保存在本机 frontend.log"
      >
        <pre style={{ margin: 0, whiteSpace: "pre-wrap", wordBreak: "break-word", fontSize: "12px", lineHeight: 1.5, maxHeight: "45vh", overflow: "auto" }}>
          {logText}
        </pre>
        <div className="m-button-row" style={{ marginTop: "12px" }}>
          <Button
            icon="copy"
            onClick={() => void (async () => {
              const copied = await copyTextToClipboard(logText);
              toast(copied ? "错误日志已复制" : "复制失败，请长按日志手动复制");
            })()}
          >
            复制日志
          </Button>
        </div>
      </BottomSheet>

      <BottomSheet
        open={cloudRestoreVersion != null}
        onClose={() => setCloudRestoreVersion(null)}
        title="恢复云端备份？"
        subtitle={cloudBackups.find((backup) => backup.version === cloudRestoreVersion)?.createdAt}
      >
        <Banner tone="warn">
          会用所选版本替换当前工作区，并保存为一个新的云端版本；恢复前会先保存当前工作区。
        </Banner>
        <div className="m-button-row">
          <Button onClick={() => setCloudRestoreVersion(null)}>取消</Button>
          <Button variant="primary" disabled={Boolean(busy) || draftRecoveryPending} onClick={restoreCloudPoint}>确认恢复</Button>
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
      toast(isNative
        ? `新增 ${result.report.added} 只，更新 ${result.report.updated} 只`
        : `已导入当前工作区，尚未同步到云端`);
      back();
    } catch (reason) {
      setError(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Page>
      <AppBar title="导入持仓" subtitle="粘贴表格或选择文件" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <Banner icon="info">表头必须为：基金代码、基金名称、持有份额、每份成本。字段用 Tab 分隔，缺失项填“-”。</Banner>
          <div className="m-button-row">
            <Button icon="folder" disabled={busy} onClick={() => void loadFile()}>选择持仓文件</Button>
            <Button icon="guide" disabled={busy} onClick={() => void api.copyHoldingsImportTemplate().then((copied) => {
              if (copied) toast("导入模板已复制");
            }).catch((reason) => setError(formatError(reason)))}>复制模板</Button>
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
  const [theme, setTheme] = useState(() => normalizeMobileTheme(board.settings.theme));
  const [busy, setBusy] = useState(false);
  const saved = useRef(false);
  const initialTheme = useRef(normalizeMobileTheme(board.settings.theme));

  useEffect(() => () => {
    if (saved.current) return;
    applyMobileTheme(resolveMobileTheme(initialTheme.current, systemPrefersDark()));
  }, []);

  const save = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const interval = [5, 10, 30, 60].includes(board.settings.refreshInterval)
        ? board.settings.refreshInterval
        : 10;
      const next = await api.saveSettings(theme, interval);
      storeMobileTheme(next.settings.theme);
      applyMobileTheme(resolveMobileTheme(next.settings.theme, systemPrefersDark()));
      saved.current = true;
      updateBoard(next);
      toast("外观设置已保存");
      back();
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Page>
      <AppBar title="外观" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <Card>
            <SectionTitle title="外观主题" hint="选择白色或黑色后，不受手机系统深浅色影响" />
            <Segmented
              value={theme}
              options={[
                { value: "system", label: "跟随系统" },
                { value: "light", label: "白色" },
                { value: "dark", label: "黑色" }
              ]}
              onChange={(value) => {
                setTheme(value);
                applyMobileTheme(resolveMobileTheme(value, systemPrefersDark()));
              }}
            />
            <div className={`m-theme-preview ${resolveMobileTheme(theme, systemPrefersDark()) === "dark" ? "dark" : ""}`}>
              <div className="m-theme-preview-bar" />
              <div className="m-theme-preview-card"><span /><b /><em /></div>
              <div className="m-theme-preview-card"><span /><b /><em /></div>
            </div>
          </Card>
          <Banner icon="timer">App 在前台时每 {MOBILE_REFRESH_SECONDS} 秒自动更新；回到前台会立即补拉。弱网时先显示上次数据。</Banner>
          <Button variant="primary" block disabled={busy} onClick={() => void save()}>{busy ? "正在保存…" : "保存设置"}</Button>
        </div>
      </div>
    </Page>
  );
}

type WebCheckPhase = "idle" | "checking" | "current" | "available" | "error";

function formatUpdateSize(value: number | null): string {
  if (!value || !Number.isFinite(value) || value <= 0) return "";
  if (value < 1024 * 1024) return `${(value / 1024).toFixed(0)} KB`;
  return `${(value / 1024 / 1024).toFixed(1)} MB`;
}

function currentModuleEntry(): string {
  const script = document.querySelector<HTMLScriptElement>('script[type="module"][src]');
  const source = script?.getAttribute("src");
  if (!source) return "";
  try {
    return new URL(source, window.location.href).pathname;
  } catch {
    return "";
  }
}

function moduleEntryFromHtml(html: string): string {
  const document = new DOMParser().parseFromString(html, "text/html");
  const script = document.querySelector<HTMLScriptElement>('script[type="module"][src]');
  const source = script?.getAttribute("src");
  if (!source) return "";
  try {
    return new URL(source, window.location.href).pathname;
  } catch {
    return "";
  }
}

function formatCheckTime(value: number): string {
  return new Date(value).toLocaleTimeString("zh-CN", {
    hour12: false,
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit"
  });
}

export function AboutScreen() {
  const { back, push, toast, nativeUpdate } = useMobile();
  const [webCheck, setWebCheck] = useState<WebCheckPhase>("idle");
  const [checkedAt, setCheckedAt] = useState<number | null>(null);
  const [error, setError] = useState("");
  const checkRequest = useRef<AbortController | null>(null);
  const checkBusy = useRef(false);
  const disposed = useRef(false);

  useEffect(() => () => {
    disposed.current = true;
    checkRequest.current?.abort();
  }, []);

  const check = async () => {
    if (checkBusy.current) return;
    checkBusy.current = true;
    checkRequest.current?.abort();
    const controller = new AbortController();
    checkRequest.current = controller;
    setWebCheck("checking");
    setError("");
    const timeout = window.setTimeout(() => controller.abort(), 12_000);
    try {
      const response = await fetch(`/index.html?__check=${Date.now()}`, {
        cache: "no-store",
        signal: controller.signal
      });
      if (!response.ok) throw new Error(`读取网页版本失败（${response.status}）`);
      const currentEntry = currentModuleEntry();
      const latestEntry = moduleEntryFromHtml(await response.text());
      if (!currentEntry || !latestEntry) {
        throw new Error("无法确认当前网页版本，请刷新页面后重试。");
      }
      if (disposed.current) return;
      setCheckedAt(Date.now());
      const isCurrent = currentEntry === latestEntry;
      setWebCheck(isCurrent ? "current" : "available");
      toast(isCurrent ? "当前已是最新网页版" : "发现新网页版本，可刷新页面");
    } catch (reason) {
      if (disposed.current) return;
      if (controller.signal.aborted) {
        setError("检查超时，请检查网络后重试。");
      } else {
        setError(formatError(reason) || "检查失败，请稍后重试。");
      }
      setWebCheck("error");
      toast("检查失败，请稍后重试");
    } finally {
      checkBusy.current = false;
      window.clearTimeout(timeout);
      if (checkRequest.current === controller) checkRequest.current = null;
    }
  };

  const nativeProgress = nativeUpdate?.total && nativeUpdate.total > 0
    ? Math.min(100, Math.round((nativeUpdate.downloaded / nativeUpdate.total) * 100))
    : 0;
  const nativeBusy = nativeUpdate != null
    && ["checking", "available", "downloading", "activating"].includes(nativeUpdate.phase);
  const nativeButtonLabel = (() => {
    if (!nativeUpdate) return "";
    if (nativeUpdate.phase === "checking") return "正在检查…";
    if (nativeUpdate.phase === "available") return "正在准备更新…";
    if (nativeUpdate.phase === "downloading") {
      return nativeProgress > 0 ? `正在准备更新 ${nativeProgress}%` : "正在准备更新…";
    }
    if (nativeUpdate.phase === "ready") return "重启以更新";
    if (nativeUpdate.phase === "activating") return "正在重启…";
    if (nativeUpdate.phase === "error" && nativeUpdate.version) return "重新准备更新";
    if (nativeUpdate.phase === "error") return "重试检查";
    return "检查更新";
  })();
  const nativeAction = () => {
    if (!nativeUpdate || nativeBusy) return;
    if (nativeUpdate.phase === "ready") {
      void nativeUpdate.restartToUpdate();
      return;
    }
    if (nativeUpdate.phase === "error" && nativeUpdate.version) {
      void nativeUpdate.prepareUpdate();
      return;
    }
    void nativeUpdate.checkNow();
  };

  return (
    <Page>
      <AppBar title="关于与更新" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <Card className="m-about-card">
            <div className="m-about-mark"><Icon name="dashboard" size={30} /></div>
            <h2>{isNative ? "基金看板 Android" : "基金看板 网页版"}</h2>
            <p>版本 {isNative ? MOBILE_VERSION : WEB_BUILD}</p>
            <span>持仓管理 · 公开行情展示 · 不连接交易账户</span>
          </Card>
          {nativeUpdate ? (
            <Card className="m-native-update-card">
              <SectionTitle title="应用更新" hint="重启后生效" />
              <div className="m-native-update-summary">
                <div>
                  <span>当前版本</span>
                  <b>v{MOBILE_VERSION}</b>
                </div>
                <div>
                  <span>{nativeUpdate.hasUpdate ? "可用版本" : "更新状态"}</span>
                  <b>{nativeUpdate.version ?? (nativeUpdate.phase === "current" ? "已是最新" : "—")}</b>
                </div>
              </div>
              {nativeUpdate.hasUpdate && (
                <Banner tone={nativeUpdate.phase === "error" ? "warn" : "success"}>
                  {nativeUpdate.phase === "ready"
                    ? `新版本 ${nativeUpdate.version} 已下载，重启后生效。`
                    : nativeUpdate.phase === "error"
                      ? nativeUpdate.error
                      : `发现新版本 ${nativeUpdate.version}，正在后台准备更新。`}
                </Banner>
              )}
              {!nativeUpdate.hasUpdate && nativeUpdate.phase === "current" && (
                <Banner tone="success">当前界面已是最新版本。</Banner>
              )}
              {!nativeUpdate.hasUpdate && nativeUpdate.phase === "error" && (
                <Banner tone="warn">{nativeUpdate.error}</Banner>
              )}
              {nativeUpdate.notes && (
                <p className="m-native-update-notes">{nativeUpdate.notes}</p>
              )}
              {(nativeUpdate.phase === "downloading" || nativeUpdate.phase === "available") && (
                <div className="m-native-update-progress" aria-label="更新下载进度">
                  <div>
                    <span>正在校验并下载资源包</span>
                    <b>{nativeProgress > 0 ? `${nativeProgress}%` : formatUpdateSize(nativeUpdate.bundleSize)}</b>
                  </div>
                  <i><em style={{ width: nativeProgress > 0 ? `${nativeProgress}%` : "8%" }} /></i>
                </div>
              )}
              <Button variant="primary" block disabled={nativeBusy} onClick={nativeAction}>
                {nativeButtonLabel}
              </Button>
              <p className="m-chart-note">
                更新完成后重启应用即可生效；如果新版本无法正常运行，会自动恢复上一版本。
                部分需要重新安装应用的更新会单独提示。
              </p>
            </Card>
          ) : !isNative ? (
            <Card>
              <SectionTitle title="检查更新" hint="检查网页版构建" />
              {webCheck === "checking" && (
                <Banner icon="refresh">正在检查网页版是否有更新…</Banner>
              )}
              {webCheck === "current" && (
                <Banner tone="success" icon="check">当前已是最新网页版。</Banner>
              )}
              {webCheck === "available" && (
                <Banner tone="success" icon="download">发现新网页版本，刷新页面后生效。</Banner>
              )}
              {error && <Banner tone="error">{error}</Banner>}
              {checkedAt && webCheck !== "checking" && (
                <p className="m-chart-note">上次检查 {formatCheckTime(checkedAt)}</p>
              )}
              {webCheck === "available" ? (
                <Button variant="primary" block onClick={() => window.location.reload()}>
                  刷新页面使用新版本
                </Button>
              ) : (
                <Button variant="primary" block disabled={webCheck === "checking"} onClick={() => void check()}>
                  {webCheck === "checking" ? (
                    <>
                      <span className="m-spinner small" />
                      正在检查…
                    </>
                  ) : webCheck === "idle" ? "检查更新" : "重新检查"}
                </Button>
              )}
            </Card>
          ) : null}
          <div className="m-settings-group">
            <ActionRow icon="shield" title="免责声明与数据来源" onClick={() => push({ kind: "disclaimer" })} />
            <ActionRow
              icon="guide"
              title="应用版本说明"
              subtitle={isNative ? `Android v${MOBILE_VERSION}` : `网页版构建 ${WEB_BUILD}`}
              value="查看"
              onClick={() => push({ kind: "version-notes" })}
            />
          </div>
          <p className="m-about-foot">FundDesk 是基金持仓记录与公开行情展示工具，不提供交易、开户、荐股或收益承诺。</p>
        </div>
      </div>
    </Page>
  );
}

export function VersionNotesScreen() {
  const { back } = useMobile();
  return (
    <Page>
      <AppBar title="应用版本说明" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          <Card className="m-version-current">
            <span>{isNative ? "Android 版" : "网页版"}</span>
            <b>{isNative ? `v${MOBILE_VERSION}` : WEB_BUILD}</b>
            <small>{isNative ? "当前安装版本" : "当前网页构建"}</small>
          </Card>
          <SectionTitle title="近期功能更新" hint={isNative ? RELEASE_NOTES_TAG : undefined} />
          <Card className="m-version-notes">
            <ul>
              {(isNative ? RELEASE_NOTES : WEB_RELEASE_NOTES).map((note) => <li key={note}>{note}</li>)}
            </ul>
          </Card>
          <p className="m-about-foot">版本说明会随应用更新同步调整。</p>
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
          <p>基金看板是持仓记录和公开数据展示工具，不构成投资建议，不提供交易、开户、申购赎回、荐股、代客理财或收益承诺。</p>
          <h2>行情与估值</h2>
          <p>净值、盘中估算、指数、期货、板块与资金流来自公开接口，可能延迟、缺失或出现错误。盘中估算不是官方净值，也不能作为成交依据。</p>
          <h2>{isNative ? "本地数据" : "数据与隐私"}</h2>
          <p>{isNative
            ? "持仓和设置只保存在本机，不上传账号或持仓。导出备份、图片和分享文件可能包含个人持仓信息，请自行确认接收对象。"
            : "网页版需要手机号账号。编辑后的工作副本默认只保留在当前浏览器和会话中，只有点击「同步到云端」才写入账号；不接入交易账户。导出备份、图片和分享文件可能包含个人持仓信息，请自行确认接收对象。"}</p>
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
  const [savingQr, setSavingQr] = useState<"wechat" | "qq" | "">("");
  const [zoomedQr, setZoomedQr] = useState<"wechat" | "qq" | "">("");
  const closeButtonRef = useRef<HTMLButtonElement>(null);
  const remoteQr = useCommunityQr();
  const groupQr = remoteQr.imageUrl;
  const channels = [
    {
      id: "wechat" as const,
      label: "微信号",
      value: "jzq301",
      image: groupQr ?? communityWechatQr,
      title: groupQr ? "微信群" : "微信交流",
      hint: groupQr
        ? `微信扫一扫加入微信群；群二维码有效期至 ${formatCommunityQrExpiry(remoteQr.expiresAt)}，过期可添加微信号拉群。`
        : "用微信扫一扫添加好友，或搜索微信号。添加好友后会邀请你进群。"
    },
    {
      id: "qq" as const,
      label: "QQ 群号",
      value: "1136019309",
      image: communityQqQr,
      title: "基金看板交流群",
      hint: "用手机 QQ 扫码，或在 QQ「找群」中搜索群号。"
    }
  ];

  const zoomed = channels.find((channel) => channel.id === zoomedQr) ?? null;

  useEffect(() => {
    if (!zoomed) return;
    const previousFocus = document.activeElement as HTMLElement | null;
    const previousOverflow = document.body.style.overflow;
    // 锁定底层页面滚动，避免在浮层上滑动时带动社群页。
    document.body.style.overflow = "hidden";
    closeButtonRef.current?.focus();
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setZoomedQr("");
    };
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      document.body.style.overflow = previousOverflow;
      previousFocus?.focus?.();
    };
  }, [zoomed]);

  const copy = async (channel: (typeof channels)[number]) => {
    try {
      await navigator.clipboard.writeText(channel.value);
      toast(`已复制${channel.label} ${channel.value}`);
    } catch {
      toast(`${channel.label}：${channel.value}`);
    }
  };

  const saveQr = async (channel: (typeof channels)[number]) => {
    if (savingQr) return;
    setSavingQr(channel.id);
    try {
      const image = new Image();
      await new Promise<void>((resolve, reject) => {
        image.onload = () => resolve();
        image.onerror = () => reject(new Error("无法读取二维码图片"));
        image.src = channel.image;
        if (image.complete && image.naturalWidth > 0) resolve();
      });
      const canvas = document.createElement("canvas");
      canvas.width = image.naturalWidth;
      canvas.height = image.naturalHeight;
      const context = canvas.getContext("2d");
      if (!context) throw new Error("无法处理二维码图片");
      context.drawImage(image, 0, 0);
      const encoded = canvas.toDataURL("image/png").split(",", 2)[1];
      if (!encoded) throw new Error("无法生成二维码图片");
      const saved = await api.saveMobileImage(`${channel.title}.png`, encoded);
      if (saved) toast("二维码已保存");
    } catch (reason) {
      toast(formatError(reason));
    } finally {
      setSavingQr("");
    }
  };

  return (
    <Page>
      <AppBar title="加入社群" subtitle="交流使用体验、反馈问题和提出建议" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container">
          {channels.map((channel) => (
            <Card className="m-qr-card" key={channel.id}>
              <button
                type="button"
                className="m-qr-zoom"
                onClick={() => setZoomedQr(channel.id)}
                aria-label={`放大查看${channel.title}二维码`}
              >
                <img src={channel.image} alt={`${channel.title}二维码`} />
              </button>
              <div>
                <b>{channel.title}</b>
                <span>{channel.label}</span>
                <strong>{channel.value}</strong>
                <p className="m-qr-hint">{channel.hint}</p>
                <Button icon="copy" onClick={() => void copy(channel)}>复制{channel.label}</Button>
                <Button
                  icon="download"
                  disabled={Boolean(savingQr)}
                  onClick={() => void saveQr(channel)}
                >
                  {savingQr === channel.id ? "正在保存…" : "保存二维码"}
                </Button>
              </div>
            </Card>
          ))}
          <p className="m-chart-note">点击二维码可放大查看；手机不能直接识别自己屏幕上的二维码，可保存对应图片后从相册识别。</p>
          <Banner icon="info">社群只用于使用交流和问题反馈，不提供荐股、代客理财或交易服务。</Banner>
        </div>
      </div>
      {zoomed && (
        <div
          className="m-qr-lightbox"
          role="dialog"
          aria-modal="true"
          aria-label={`${zoomed.title}二维码大图`}
          onClick={(event) => {
            if (event.target === event.currentTarget) setZoomedQr("");
          }}
        >
          <button
            ref={closeButtonRef}
            type="button"
            className="m-qr-lightbox-close"
            onClick={() => setZoomedQr("")}
            aria-label="关闭二维码预览"
          >
            <Icon name="close" size={20} />
          </button>
          <img src={zoomed.image} alt={`${zoomed.title}二维码大图`} />
          <div className="m-qr-lightbox-caption">
            <b>{zoomed.title}</b>
            <span>{zoomed.value}</span>
          </div>
        </div>
      )}
    </Page>
  );
}

export function ShareScreen() {
  const { back, toast } = useMobile();
  const [busy, setBusy] = useState<"share" | "message" | "link" | "">("");
  const [status, setStatus] = useState<{ text: string; error?: boolean } | null>(null);

  const run = async (action: Exclude<typeof busy, "">, task: () => Promise<void>) => {
    if (busy) return;
    setBusy(action);
    try {
      await task();
    } finally {
      setBusy("");
    }
  };

  const copyMessage = () => run("message", async () => {
    const copied = await copyTextToClipboard(APP_SHARE_COPY);
    setStatus(copied
      ? { text: "分享文案已复制。打开微信或 QQ 群，粘贴并发送即可。" }
      : { text: "复制失败，请长按上方分享文案手动复制。", error: true });
    toast(copied ? "分享文案已复制" : "复制失败，请手动选择文案");
  });

  const copyLink = () => run("link", async () => {
    const copied = await copyTextToClipboard(APP_SHARE_URL);
    setStatus(copied
      ? { text: "官网链接已复制。" }
      : { text: "复制失败，请长按官网地址手动复制。", error: true });
    toast(copied ? "官网链接已复制" : "复制失败，请手动选择链接");
  });

  const openSystemShare = () => run("share", async () => {
    const result = await shareApp();
    if (result === "shared") {
      setStatus({ text: "系统分享已打开。请选择微信或 QQ，再选择好友或群聊。" });
      return;
    }
    if (result === "cancelled") return;
    const copied = await copyTextToClipboard(APP_SHARE_COPY);
    if (copied) {
      setStatus({ text: "当前环境未能直接打开系统分享，已复制分享文案。打开微信或 QQ 群粘贴发送即可。" });
      toast("已复制分享文案");
    } else {
      setStatus({ text: "系统分享未打开，复制也失败了。请长按上方分享文案手动复制。", error: true });
      toast("请手动选择分享文案");
    }
  });

  return (
    <Page>
      <AppBar title="分享给朋友" subtitle="复制文案，或发送到微信、QQ 群" onBack={back} compact />
      <div className="m-scroll">
        <div className="m-container m-share-page">
          <section className="m-share-hero">
            <div className="m-share-brand">
              <span className="m-share-logo"><Icon name="dashboard" size={28} /></span>
              <div>
                <span>FundDesk</span>
                <strong>基金看板</strong>
              </div>
            </div>
            <h2>把基金看板<br />分享给朋友</h2>
            <p>持仓、行情与观察工具，一处查看。</p>
            <div className="m-share-tags" aria-label="主要功能">
              <span>持仓记录</span>
              <span>行情中心</span>
              <span>红利观察</span>
              <span>期货走势</span>
            </div>
          </section>

          <Card className="m-share-message-card">
            <SectionTitle title="分享文案" hint="已包含官网链接" />
            <div className="m-share-message">
              <strong>{APP_SHARE_TITLE}</strong>
              <p>{APP_SHARE_BODY}</p>
              <small>电脑版与手机网页版：</small>
            </div>
            <button
              type="button"
              className="m-share-link-row"
              disabled={Boolean(busy)}
              aria-label="复制官网链接"
              onClick={() => void copyLink()}
            >
              <span>{APP_SHARE_URL}</span>
              <Icon name="copy" size={17} />
            </button>
          </Card>

          <div className="m-share-actions">
            <Button
              variant="primary"
              block
              icon="share"
              disabled={Boolean(busy)}
              onClick={() => void openSystemShare()}
            >
              {busy === "share" ? "正在打开…" : "分享到微信、QQ 等"}
            </Button>
            <Button
              block
              icon="copy"
              disabled={Boolean(busy)}
              onClick={() => void copyMessage()}
            >
              {busy === "message" ? "正在复制…" : "复制分享文案"}
            </Button>
          </div>

          {status && (
            <Banner tone={status.error ? "error" : "success"} icon={status.error ? "warning" : "check"}>
              {status.text}
            </Banner>
          )}

          <p className="m-share-help">
            系统分享会打开手机自带的分享面板，选择微信或 QQ 后再选择好友或群聊。
            {systemShareSupported()
              ? "如果没有出现目标应用，可以复制文案后直接粘贴发送。"
              : "当前环境可能不支持系统分享，按钮会自动改为复制分享文案。"}
          </p>
          <p className="m-share-help">分享内容只有官网地址和介绍，不会包含你的持仓或账号信息。</p>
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
    ["04", "批量导入", "从支付宝、天天基金截取持仓，用 AI 按四列模板生成表格；确认预览后再导入。"],
    ["05", "同步与备份", isNative
      ? "数据只保存在本机。导出完整备份文件可换机或回到电脑端恢复，恢复前会自动保存当前工作区。"
      : "编辑后先保存在当前工作区，点击「同步到云端」才写入账号。也可导出完整备份文件，在电脑端或另一台设备恢复。"],
    ["06", "刷新与弱网", "仅在前台按设置间隔刷新。回前台会补拉一次；失败时保留上次数据和时间。"]
  ];
  return (
    <Page>
      <AppBar title="使用向导" subtitle={isNative ? "六步了解 FundDesk Android" : "六步了解网页版"} onBack={back} compact />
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
