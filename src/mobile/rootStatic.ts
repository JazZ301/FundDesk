import MobileRoot from "./MobileRoot";

export default function loadMobileRoot(): Promise<{ default: typeof MobileRoot }> {
  return Promise.resolve({ default: MobileRoot });
}