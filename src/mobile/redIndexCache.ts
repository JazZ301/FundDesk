import { api, type RedIndexBoard } from "../api";
import { readCached } from "./readCache";

/// 红利估值是日频数据，后端已按交易日缓存。客户端保留 10 分钟，
/// 避免看板预览和完整指数页来回切换时重复下载 500KB 级的历史与 RSI 数据。
const RED_INDEX_CACHE_MS = 10 * 60 * 1000;
const RED_INDEX_KEY = "mobile:red-index";

export function loadRedIndex(force = false): Promise<RedIndexBoard> {
  return readCached(
    RED_INDEX_KEY,
    RED_INDEX_CACHE_MS,
    () => api.redIndexValuation(force),
    { force }
  );
}
