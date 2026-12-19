export default function loadMobileRoot(): Promise<{ default: typeof import("./MobileRoot").default }> {
  return import("./MobileRoot");
}