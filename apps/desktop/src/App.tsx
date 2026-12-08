import { Overlay } from "./overlay/Overlay";
import { tauriBridge } from "./overlay/bridge";

export default function App() {
  return <Overlay bridge={tauriBridge} />;
}
