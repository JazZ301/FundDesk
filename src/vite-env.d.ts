/// <reference types="vite/client" />

declare module "@mobile-root" {
  import type { ComponentType } from "react";

  const loadMobileRoot: () => Promise<{ default: ComponentType }>;
  export default loadMobileRoot;
}