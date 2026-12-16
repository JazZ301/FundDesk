import { useEffect, useState } from "react";
import {
  peekCommunityQr,
  refreshCommunityQr,
  type CommunityQrState
} from "./communityQr";

export function useCommunityQr(): CommunityQrState {
  const [state, setState] = useState<CommunityQrState>(() => peekCommunityQr());

  useEffect(() => {
    let active = true;
    // 进入社群页时主动校验一次服务端元数据：绕过短暂负缓存，且同版本复用已缓存图片。
    void refreshCommunityQr({ force: true }).then((result) => {
      if (!active) return;
      setState({ ...result, needsRefresh: false });
    });
    return () => {
      active = false;
    };
  }, []);

  return state;
}
