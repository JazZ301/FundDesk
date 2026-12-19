import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type FormEvent,
  type KeyboardEvent as ReactKeyboardEvent,
  type ReactNode
} from "react";
import {
  ApiError,
  chinaTodayText,
  formatError,
  sipApi,
  type SipNextExecutionView,
  type SipPlanDetailResponse
} from "../../api";
import { useOptionalAuth } from "../auth";
import { useMobile } from "../context";
import { useMobileHideMoney } from "../hideMoney";
import { useSipOverview } from "../sipContext";
import {
  createSipIdempotencyKey,
  defaultSipFormState,
  SIP_FREQUENCY_OPTIONS,
  SIP_MAX_DATE,
  SIP_MONTH_DAY_OPTIONS,
  SIP_WEEKDAY_OPTIONS,
  sipFieldForServerError,
  sipPayloadFingerprint,
  validateSipForm,
  type SipFormErrors,
  type SipFormField,
  type SipFormState,
  type SipFrequency
} from "../sipForm";
import {
  describeSipFeeLookup,
  useSipFundFeeLookup,
  type SipFeeLookupState
} from "../../shared/sipFee";
import {
  formatSipAmount,
  formatSipDate,
  formatSipSchedule,
  sipFundName
} from "../sipFormat";
import {
  AppBar,
  Banner,
  Button,
  Card,
  EmptyState,
  Icon,
  IconButton,
  Page,
  Spinner
} from "../ui";

const HIDDEN_MONEY = "••••";

type PreviewState =
  | { status: "idle" }
  | { status: "loading" }
  | { status: "ready"; asOfDate: string; nextExecution: SipNextExecutionView | null }
  | { status: "error" };

function HiddenMoney({ hidden, children }: { hidden: boolean; children: ReactNode }) {
  if (!hidden) return <>{children}</>;
  return <span aria-label="金额已隐藏">{HIDDEN_MONEY}</span>;
}

function weekdayLabel(value: number | null): string {
  return SIP_WEEKDAY_OPTIONS.find((option) => option.value === value)?.label ?? "—";
}

export default function SipPlanNewScreen({ fundCode }: { fundCode?: string }) {
  const { back, board, toast } = useMobile();
  const auth = useOptionalAuth();
  const sip = useSipOverview();
  const [hidden, setHidden] = useMobileHideMoney();
  const snapshot = sip?.snapshot ?? null;
  const asOfDate = snapshot?.asOfDate || chinaTodayText();
  const [form, setForm] = useState<SipFormState>(() =>
    defaultSipFormState({ fundCode, today: sip?.snapshot?.asOfDate || chinaTodayText() })
  );
  const [touched, setTouched] = useState<Partial<Record<SipFormField, boolean>>>({});
  const [submitAttempted, setSubmitAttempted] = useState(false);
  const [serverErrors, setServerErrors] = useState<SipFormErrors>({});
  const [submitError, setSubmitError] = useState("");
  const [submitting, setSubmitting] = useState(false);
  const [created, setCreated] = useState<SipPlanDetailResponse | null>(null);
  const [preview, setPreview] = useState<PreviewState>({ status: "idle" });
  const [previewNonce, setPreviewNonce] = useState(0);
  const composingRef = useRef(false);
  const submittingRef = useRef(false);
  const previewSeq = useRef(0);
  const idempotencyRef = useRef<{ fingerprint: string; key: string } | null>(null);
  const feeEditedRef = useRef(false);
  const [feeLookup, setFeeLookup] = useState<SipFeeLookupState>({ status: "idle" });
  const handleFeeLookup = useCallback((next: SipFeeLookupState) => {
    setFeeLookup(next);
    if (feeEditedRef.current) return;
    if (next.status === "ready" && next.fee.feeRate) {
      const feeRate = next.fee.feeRate;
      setForm((current) => (current.feeRate === feeRate ? current : { ...current, feeRate }));
    } else {
      setForm((current) => (current.feeRate ? { ...current, feeRate: "" } : current));
    }
  }, []);
  const capability = snapshot?.capability;
  const canCreate = Boolean(
    capability?.entryEnabled
    && sip?.capabilityFresh
    && !sip?.offline
    && !sip?.error
    && !sip?.reauthRequired
  );
  useSipFundFeeLookup(form.fundCode, handleFeeLookup, canCreate && !created);
  const validation = useMemo(() => validateSipForm(form, asOfDate), [form, asOfDate]);
  const payloadKey = validation.payload ? sipPayloadFingerprint(validation.payload) : "";

  useEffect(() => {
    if (!canCreate || !validation.payload || created) {
      previewSeq.current += 1;
      setPreview({ status: "idle" });
      return;
    }
    const payload = validation.payload;
    const seq = ++previewSeq.current;
    setPreview({ status: "loading" });
    const timer = window.setTimeout(() => {
      void sipApi.preview(payload).then((response) => {
        if (previewSeq.current !== seq) return;
        setPreview({
          status: "ready",
          asOfDate: response.asOfDate,
          nextExecution: response.nextExecution
        });
      }).catch(() => {
        if (previewSeq.current !== seq) return;
        setPreview({ status: "error" });
      });
    }, 200);
    return () => window.clearTimeout(timer);
  }, [canCreate, created, payloadKey, previewNonce]);

  const updateForm = (patch: Partial<SipFormState>) => {
    setForm((current) => ({ ...current, ...patch }));
    setSubmitError("");
    setServerErrors((current) => {
      const keys = Object.keys(patch) as SipFormField[];
      if (!keys.some((key) => key in current)) return current;
      const next = { ...current };
      for (const key of keys) delete next[key];
      return next;
    });
  };

  const touch = (field: SipFormField) => {
    setTouched((current) => (current[field] ? current : { ...current, [field]: true }));
  };

  const chooseFrequency = (frequency: SipFrequency) => {
    updateForm({
      frequency,
      weekday: form.weekday ?? 1,
      day: form.day ?? 1
    });
  };

  const visibleError = (field: SipFormField): string | undefined => {
    if (serverErrors[field]) return serverErrors[field];
    if (!submitAttempted && !touched[field]) return undefined;
    return validation.errors[field];
  };

  const submit = async () => {
    if (composingRef.current || submittingRef.current) return;
    setSubmitAttempted(true);
    if (!canCreate) {
      setSubmitError("当前无法创建计划：新建入口未开放、离线或云端状态读取失败。");
      return;
    }
    if (typeof navigator !== "undefined" && navigator.onLine === false) {
      setSubmitError("当前处于离线状态，恢复网络后才能创建计划；不会在本地创建。");
      return;
    }
    const result = validateSipForm(form, asOfDate);
    if (!result.payload) {
      setSubmitError("请先修正表单中标记为无效的内容。");
      return;
    }
    const payload = result.payload;
    const fingerprint = sipPayloadFingerprint(payload);
    if (!idempotencyRef.current || idempotencyRef.current.fingerprint !== fingerprint) {
      idempotencyRef.current = { fingerprint, key: createSipIdempotencyKey() };
    }
    submittingRef.current = true;
    setSubmitting(true);
    setSubmitError("");
    setServerErrors({});
    try {
      const response = await sipApi.createPlan(payload, idempotencyRef.current.key);
      setCreated(response);
      toast("定投计划已创建，云端将自动运行");
      void sip?.refresh();
    } catch (reason) {
      if (reason instanceof ApiError) {
        const field = sipFieldForServerError(reason.code, reason.message);
        if (field !== "form") {
          setServerErrors({ [field]: reason.message });
        } else if (reason.code === "sip_entry_unavailable") {
          setSubmitError("定投新建入口暂未开放；既有计划仍会继续由云端运行。");
          void sip?.refresh();
        } else if (reason.status === 401) {
          setSubmitError("登录状态已失效，请重新登录后再创建。");
        } else {
          setSubmitError(formatError(reason));
        }
      } else {
        setSubmitError(formatError(reason));
      }
    } finally {
      submittingRef.current = false;
      setSubmitting(false);
    }
  };

  const onSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    void submit();
  };
  const onFormKeyDown = (event: ReactKeyboardEvent<HTMLFormElement>) => {
    if (event.key === "Enter" && (event.nativeEvent.isComposing || event.keyCode === 229)) {
      event.preventDefault();
    }
  };

  const header = (
    <AppBar
      title="新建定投计划"
      subtitle="创建后由云端自动运行"
      onBack={back}
      compact
      actions={auth ? (
        <IconButton
          icon={hidden ? "eyeOff" : "eye"}
          label={hidden ? "显示金额" : "隐藏金额"}
          onClick={() => setHidden()}
        />
      ) : undefined}
    />
  );

  if (!auth) {
    return (
      <Page className="m-sip-page">
        {header}
        <div className="m-scroll">
          <div className="m-container">
            <EmptyState
              icon="lock"
              title="登录移动端 FundDesk 账号"
              body="全自动定投计划保存在云端账号中。请在 FundDesk 移动网页版登录后再新建计划。"
            />
          </div>
        </div>
      </Page>
    );
  }

  const pendingCapability = Boolean(
    sip
    && !sip.capabilityFresh
    && !sip.offline
    && !sip.error
    && !sip.reauthRequired
  );
  const initialLoading = !sip
    || pendingCapability
    || (sip.loading && !snapshot && !sip.offline && !sip.error);
  if (initialLoading) {
    return (
      <Page className="m-sip-page">
        {header}
        <div className="m-scroll">
          <div className="m-container m-sip-container">
            <Spinner label="正在确认定投入口…" />
          </div>
        </div>
      </Page>
    );
  }

  if (!canCreate) {
    let gate: ReactNode;
    if (sip?.reauthRequired) {
      gate = (
        <EmptyState
          icon="lock"
          title="登录已失效"
          body="请重新登录后确认定投新建入口。"
        >
          <Button variant="primary" onClick={() => void auth.signOut()}>
            重新登录
          </Button>
        </EmptyState>
      );
    } else if (sip?.offline) {
      gate = (
        <EmptyState
          icon="cloud"
          title="当前离线"
          body="离线状态下不能新建定投计划，也不会在本地创建；恢复网络后会自动重新确认入口。"
        />
      );
    } else if (sip?.error) {
      gate = (
        <EmptyState
          icon="warning"
          title="定投状态读取失败"
          body={sip.error}
        >
          <Button
            variant="primary"
            icon="refresh"
            disabled={Boolean(sip.refreshing)}
            onClick={() => void sip.refresh()}
          >
            {sip.refreshing ? "正在读取…" : "重新读取"}
          </Button>
        </EmptyState>
      );
    } else if (capability?.existingAccess) {
      gate = (
        <EmptyState
          icon="lock"
          title="暂不能新建计划"
          body="当前账号的新建入口未开放；既有计划仍会由云端继续运行，你仍可查看自动结果。"
        />
      );
    } else {
      gate = (
        <EmptyState
          icon="lock"
          title="定投计划暂未开放"
          body="当前账号未开放定投入口，暂不能新建计划。"
        />
      );
    }
    return (
      <Page className="m-sip-page">
        {header}
        <div className="m-scroll">
          <div className="m-container m-sip-container">{gate}</div>
        </div>
      </Page>
    );
  }

  if (created) {
    const plan = created.plan;
    const next = created.nextExecution;
    const name = sipFundName(board, plan.fundCode);
    return (
      <Page className="m-sip-page">
        <AppBar
          title="定投计划已创建"
          onBack={back}
          compact
          actions={(
            <IconButton
              icon={hidden ? "eyeOff" : "eye"}
              label={hidden ? "显示金额" : "隐藏金额"}
              onClick={() => setHidden()}
            />
          )}
        />
        <div className="m-scroll">
          <div className="m-container m-sip-container">
            <Card className="m-sip-created">
              <span className="m-sip-created-icon"><Icon name="check" size={26} /></span>
              <h2>已开启全自动定投</h2>
              <p className="m-sip-created-copy">
                计划已保存到云端账号，将按计划与公开净值自动运行并更新持仓，无需逐期操作。
              </p>
              <dl className="m-sip-created-facts">
                <div>
                  <dt>基金</dt>
                  <dd>{name} · {plan.fundCode}</dd>
                </div>
                <div>
                  <dt>每期金额</dt>
                  <dd>
                    <HiddenMoney hidden={hidden}>{formatSipAmount(plan.amount)}</HiddenMoney>
                  </dd>
                </div>
                <div>
                  <dt>周期</dt>
                  <dd>{formatSipSchedule(plan.schedule)}</dd>
                </div>
                <div>
                  <dt>开始日期</dt>
                  <dd>{formatSipDate(plan.schedule.startDate, created.asOfDate)}</dd>
                </div>
                <div>
                  <dt>下一次执行</dt>
                  <dd>
                    {next
                      ? formatSipDate(next.effectiveDate, created.asOfDate)
                      : "以系统排期为准"}
                  </dd>
                </div>
              </dl>
              <p className="m-sip-created-note">
                按计划与公开净值自动计算并更新云端持仓，不会发起真实扣款；结果不代表销售平台成交回执。
              </p>
            </Card>
            <Button variant="primary" block icon="check" onClick={back}>
              完成
            </Button>
          </div>
        </div>
      </Page>
    );
  }

  const fundError = visibleError("fundCode");
  const amountError = visibleError("amount");
  const feeRateError = visibleError("feeRate");
  const feeHint = describeSipFeeLookup(feeLookup, form.feeRate);
  const weekdayError = visibleError("weekday");
  const dayError = visibleError("day");
  const startDateError = visibleError("startDate");
  const endDateError = visibleError("endDate");
  const selectedFund = board.rows.find((row) => row.code === form.fundCode.trim());
  const needsWeekday = form.frequency === "weekly" || form.frequency === "biweekly";
  const needsDay = form.frequency === "monthly";

  return (
    <Page className="m-sip-page">
      {header}
      <div className="m-scroll">
        <div className="m-container m-sip-container">
          <Banner tone="info">
            创建一次后由云端按计划自动运行并更新持仓；不会发起真实扣款，也不需要逐期操作。
          </Banner>
          <form
            className="m-sip-form"
            noValidate
            onSubmit={onSubmit}
            onCompositionStart={() => { composingRef.current = true; }}
            onCompositionEnd={() => { composingRef.current = false; }}
            onKeyDown={onFormKeyDown}
            aria-label="新建定投计划表单"
          >
            <Card className="m-sip-form-card">
              <label className="m-field" htmlFor="sip-fund-code">
                <span>基金代码</span>
                <input
                  id="sip-fund-code"
                  name="fundCode"
                  aria-label="基金代码"
                  type="text"
                  inputMode="text"
                  autoComplete="off"
                  placeholder="如 900001"
                  value={form.fundCode}
                  aria-invalid={fundError ? true : undefined}
                  onChange={(event) => updateForm({ fundCode: event.target.value })}
                  onBlur={() => touch("fundCode")}
                />
              </label>
              {selectedFund && (
                <p className="m-sip-field-hint" data-sip-selected-fund="true">
                  已选基金：{selectedFund.name}（{selectedFund.code}）
                </p>
              )}
              {board.rows.length > 0 && (
                <div className="m-sip-fund-picks" role="group" aria-label="从看板基金中选择">
                  {board.rows.map((row) => (
                    <button
                      key={row.code}
                      type="button"
                      className={`m-chip ${form.fundCode.trim() === row.code ? "active" : ""}`}
                      aria-pressed={form.fundCode.trim() === row.code}
                      onClick={() => {
                        updateForm({ fundCode: row.code });
                        touch("fundCode");
                      }}
                    >
                      {row.name} <small>{row.code}</small>
                    </button>
                  ))}
                </div>
              )}
              {fundError && <p className="m-sip-field-error">{fundError}</p>}
            </Card>

            <Card className="m-sip-form-card">
              <label className="m-field" htmlFor="sip-amount">
                <span>每期金额（元）</span>
                <input
                  id="sip-amount"
                  name="amount"
                  aria-label="每期金额"
                  type={hidden ? "password" : "text"}
                  inputMode="decimal"
                  autoComplete="off"
                  placeholder="如 100"
                  value={form.amount}
                  aria-invalid={amountError ? true : undefined}
                  onChange={(event) => updateForm({ amount: event.target.value })}
                  onBlur={() => touch("amount")}
                />
              </label>
              <p className="m-sip-field-hint">大于 0、最多 2 位小数，单期不超过 99999999.99 元。</p>
              {amountError && <p className="m-sip-field-error">{amountError}</p>}

              <label className="m-field" htmlFor="sip-fee-rate">
                <span>预计费率（选填）</span>
                <input
                  id="sip-fee-rate"
                  name="feeRate"
                  aria-label="预计费率"
                  type="text"
                  inputMode="decimal"
                  autoComplete="off"
                  placeholder="留空按 0 计算，如 0.0015"
                  value={form.feeRate}
                  aria-invalid={feeRateError ? true : undefined}
                  onChange={(event) => {
                    feeEditedRef.current = true;
                    updateForm({ feeRate: event.target.value });
                  }}
                  onBlur={() => touch("feeRate")}
                />
              </label>
              {feeHint && (
                <p className="m-sip-field-hint" data-sip-fee-hint={feeHint.tone}>
                  {feeHint.text}
                </p>
              )}
              <p className="m-sip-field-hint">
                小数比率，不是百分数：0.15% 填 0.0015；最多 6 位小数且须小于 1；留空按 0 计算。
              </p>
              {feeRateError && <p className="m-sip-field-error">{feeRateError}</p>}
            </Card>

            <Card className="m-sip-form-card">
              <fieldset className="m-sip-fieldset">
                <legend>定投周期</legend>
                <div className="m-sip-choice-grid" role="radiogroup" aria-label="定投周期">
                  {SIP_FREQUENCY_OPTIONS.map((option) => (
                    <label
                      key={option.value}
                      className={`m-sip-choice ${form.frequency === option.value ? "active" : ""}`}
                    >
                      <input
                        type="radio"
                        name="sip-frequency"
                        value={option.value}
                        checked={form.frequency === option.value}
                        onChange={() => chooseFrequency(option.value)}
                      />
                      <span>{option.label}</span>
                    </label>
                  ))}
                </div>
              </fieldset>

              {form.frequency === "daily" && (
                <div className="m-sip-rule-note" data-sip-rule="daily">
                  <p>每日：每个自然日都是计划日。</p>
                  <p>遇非工作日自动顺延到下一个适用工作日。</p>
                  <p>同一计划多个原计划日顺延后重合时只执行一次，只生成一个自动入账批次。</p>
                </div>
              )}

              {needsWeekday && (
                <div className="m-sip-subfield">
                  <span className="m-sip-subfield-label">
                    {form.frequency === "biweekly" ? "每两周的星期" : "每周的星期"}
                  </span>
                  <div className="m-sip-weekday" role="radiogroup" aria-label="每周定投日">
                    {SIP_WEEKDAY_OPTIONS.map((option) => (
                      <label
                        key={option.value}
                        className={`m-sip-day-chip ${form.weekday === option.value ? "active" : ""}`}
                      >
                        <input
                          type="radio"
                          name="sip-weekday"
                          value={option.value}
                          checked={form.weekday === option.value}
                          onChange={() => updateForm({ weekday: option.value })}
                        />
                        <span>{option.label}</span>
                      </label>
                    ))}
                  </div>
                  {form.frequency === "biweekly" && (
                    <p className="m-sip-field-hint" data-sip-anchor="true">
                      锚定星期：{weekdayLabel(form.weekday)}（按开始日期所在周锚定，每两周在该星期执行一次）。
                    </p>
                  )}
                  <p className="m-sip-field-hint">仅可选择周一至周五（工作日）。</p>
                  {weekdayError && <p className="m-sip-field-error">{weekdayError}</p>}
                </div>
              )}

              {needsDay && (
                <div className="m-sip-subfield">
                  <label className="m-field" htmlFor="sip-month-day">
                    <span>每月日期</span>
                    <select
                      id="sip-month-day"
                      name="day"
                      aria-label="每月日期"
                      value={form.day ?? ""}
                      aria-invalid={dayError ? true : undefined}
                      onChange={(event) => {
                        const next = Number(event.target.value);
                        updateForm({ day: Number.isInteger(next) ? next : null });
                      }}
                    >
                      {SIP_MONTH_DAY_OPTIONS.map((day) => (
                        <option key={day} value={day}>{day} 日</option>
                      ))}
                    </select>
                  </label>
                  <p className="m-sip-field-hint">每月只允许 1–28 日，不提供月底选项。</p>
                  {dayError && <p className="m-sip-field-error">{dayError}</p>}
                </div>
              )}
            </Card>

            <Card className="m-sip-form-card">
              <div className="m-sip-date-row">
                <label className="m-field" htmlFor="sip-start-date">
                  <span>开始日期</span>
                  <input
                    id="sip-start-date"
                    name="startDate"
                    aria-label="开始日期"
                    type="date"
                    min={asOfDate}
                    max={SIP_MAX_DATE}
                    value={form.startDate}
                    aria-invalid={startDateError ? true : undefined}
                    onChange={(event) => updateForm({ startDate: event.target.value })}
                    onBlur={() => touch("startDate")}
                  />
                </label>
                <label className="m-field" htmlFor="sip-end-date">
                  <span>结束日期（选填）</span>
                  <input
                    id="sip-end-date"
                    name="endDate"
                    aria-label="结束日期"
                    type="date"
                    min={form.startDate || asOfDate}
                    max={SIP_MAX_DATE}
                    value={form.endDate}
                    aria-invalid={endDateError ? true : undefined}
                    onChange={(event) => updateForm({ endDate: event.target.value })}
                    onBlur={() => touch("endDate")}
                  />
                </label>
              </div>
              <p className="m-sip-field-hint">
                开始日期不能早于今天（上海时间 {asOfDate}）；结束日期不填表示长期有效，且不能早于开始日期。
              </p>
              {startDateError && <p className="m-sip-field-error">{startDateError}</p>}
              {endDateError && <p className="m-sip-field-error">{endDateError}</p>}
            </Card>

            <section className="m-card m-sip-preview" aria-label="下一次执行日预览">
              <div className="m-sip-preview-head">
                <Icon name="timer" size={16} />
                <b>下一次执行日预览</b>
              </div>
              {preview.status === "idle" && (
                <p className="m-sip-preview-copy">
                  填写完整且有效的计划信息后，由云端按官方交易日历显示下一次实际执行日。
                </p>
              )}
              {preview.status === "loading" && (
                <p className="m-sip-preview-copy">正在按官方交易日历计算下一次执行日…</p>
              )}
              {preview.status === "error" && (
                <div className="m-sip-preview-error">
                  <p>预览暂不可用，以系统排期为准；不影响创建。</p>
                  <Button variant="ghost" onClick={() => setPreviewNonce((value) => value + 1)}>
                    重新预览
                  </Button>
                </div>
              )}
              {preview.status === "ready" && (
                preview.nextExecution ? (
                  <>
                    <p className="m-sip-preview-date">
                      下一次实际执行：
                      <b>{formatSipDate(preview.nextExecution.effectiveDate, preview.asOfDate)}</b>
                    </p>
                    {preview.nextExecution.scheduledDates.length > 1 && (
                      <p className="m-sip-preview-merge">
                        包含原计划日{" "}
                        {preview.nextExecution.scheduledDates
                          .map((value) => formatSipDate(value, preview.asOfDate))
                          .join("、")}
                        ，顺延重合只执行一次。
                      </p>
                    )}
                    <p className="m-sip-preview-facts">
                      每期金额{" "}
                      <b>
                        <HiddenMoney hidden={hidden}>
                          {formatSipAmount(preview.nextExecution.amount)}
                        </HiddenMoney>
                      </b>
                      {form.feeRate.trim() ? (
                        <> · 预计费率 <b>{form.feeRate.trim()}</b></>
                      ) : null}
                    </p>
                  </>
                ) : (
                  <>
                    <p className="m-sip-preview-date">
                      下一次执行日：<b>以系统排期为准</b>
                    </p>
                    <p className="m-sip-preview-copy">
                      当前交易日历未覆盖或暂无未来期次，创建后由云端排期确定。
                    </p>
                  </>
                )
              )}
            </section>

            {submitError && <Banner tone="error">{submitError}</Banner>}
            <button
              type="submit"
              className="m-button primary block m-sip-submit"
              disabled={submitting}
              aria-busy={submitting}
            >
              {submitting ? "正在创建…" : "开启全自动定投"}
            </button>
            <p className="m-sip-form-disclaimer">
              按计划与公开净值自动更新 FundDesk 持仓，不会发起真实扣款；结果不代表销售平台成交回执。
            </p>
          </form>
        </div>
      </div>
    </Page>
  );
}
