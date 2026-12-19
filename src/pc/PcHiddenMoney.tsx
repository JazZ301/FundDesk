import type { ReactNode } from "react";

export const PC_HIDDEN_MONEY = "••••";

export function PcHiddenMoney({
  hidden,
  children
}: {
  hidden: boolean;
  children: ReactNode;
}) {
  if (!hidden) return <>{children}</>;
  return <span aria-label="金额已隐藏">{PC_HIDDEN_MONEY}</span>;
}
