// Settings and everything else this computer remembers live in Rust. The app
// reads them while its modules load, so the copy has to be here first.
import { openDeviceStore } from "./lib/device-store";

void openDeviceStore().then(() => import("./start"));
