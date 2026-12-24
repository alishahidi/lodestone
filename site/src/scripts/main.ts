import { startGit } from "./examples/git";
import { startLinks, startProposal } from "./examples/knowledge";
import { startLive } from "./examples/live";
import { startMerge } from "./examples/merge";
import { startPlan } from "./examples/plan";
import { startRequest } from "./examples/request";
import { startApproval, startPermission } from "./examples/talk";
import { startWindow } from "./examples/window";
import { startChecks } from "./filings/checks";
import { startEnd } from "./filings/end";
import { startHero } from "./filings/hero";
import { startStage } from "./filings/stage";
import { startPlanStream, startTalkStream } from "./filings/streams";
import { startSupported } from "./filings/supported";
import { startMotionButton } from "./motion";
import { startBar } from "./page/bar";
import { startCopy } from "./page/copy";
import { startMenu } from "./page/menu";
import { guardPreview } from "./page/preview";
import { startSwiped } from "./page/swiped";

const starts = [
  guardPreview,
  // First, because it knows whether anything may move.
  startMotionButton,
  startBar,
  startMenu,
  startCopy,
  startSwiped,
  startHero,
  startLive,
  startRequest,
  startPlan,
  startPlanStream,
  startPermission,
  startApproval,
  startTalkStream,
  startChecks,
  startGit,
  startMerge,
  startLinks,
  startProposal,
  startWindow,
  startSupported,
  startEnd,
  startStage,
];

for (const start of starts) {
  try {
    start();
  } catch (error) {
    // One part that fails leaves its section as it is in the HTML, and the others work.
    console.error(error);
  }
}
