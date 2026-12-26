import { join } from "node:path";

import { devHost } from "bmo-ui/bundle/dev-host.js";

import { standIn } from "./stand-in";

// The screens as a browser test reaches them: the bundle's dev host, its relay pointed at the stand-in of the
// review service. `down` ends the dev host with every process it started, and the stand-in.

const DEV_APP = join(import.meta.dirname, "..", "..", "dev-app");

export interface Host {
  address: string;
  down: () => Promise<void>;
}

/** Starts the stand-in and the dev host relaying to it, and waits until the code review screen answers. */
export async function stoodUp(): Promise<Host> {
  const service = standIn();

  return devHost({
    app: DEV_APP,
    env: { BMO_DEV_REVIEW_ADDRESS: service.address, BMO_DEV_REVIEW_TOKEN: "dev-relay" },
    screen: "/code",
    stop: () => service.stop()
  });
}
