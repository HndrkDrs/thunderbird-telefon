// Ziel der tel:-Links in Thunderbird. Reicht die Nummer weiter und räumt sich selbst weg.

import "./gemeinsam.js";
import { ausLink } from "./nummern.js";

const ziel = new URLSearchParams(location.search).get("ziel");
await messenger.runtime.sendMessage({ typ: "tel", nummer: ausLink(ziel) });

if (history.length > 1) history.back();
else await messenger.tabs.remove((await messenger.tabs.getCurrent()).id);
