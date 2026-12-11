import { isNative } from "../api";
import AuthGate from "./AuthGate";
import MobileApp from "./MobileApp";

export default function MobileRoot() {
  if (isNative) return <MobileApp />;
  return <AuthGate />;
}
