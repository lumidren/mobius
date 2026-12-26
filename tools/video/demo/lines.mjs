// Writes the narration list for voice.ps1: every line of demos.json, with a spoken form that the offline voice
// pronounces well (abbreviations spelled out). Subtitles keep the written form.
//   node tools/video/demo/lines.mjs > tools/video/out/demo/lines.json
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const demos = JSON.parse(fs.readFileSync(path.join(HERE, "demos.json"), "utf8")).videos;
const RULES = [
  [/API-0(\d)/g, "A P I zero $1"], [/API-03\/04/g, "A P I zero three and zero four"], [/\bAPI\b/g, "A P I"],
  [/MITRE ATT&CK/g, "MITRE attack"], [/ATT&CK/g, "attack"], [/\bT1190\b/g, "T eleven ninety"],
  [/\bGRC\b/g, "G R C"], [/\bCISO\b/g, "C I S O"], [/\bSOAR\b/g, "soar"], [/\bSHAP\b/g, "shap"], [/\bXAI\b/g, "X A I"],
  [/\bCVSS\b/g, "C V S S"], [/\bPCI DSS\b/g, "P C I D S S"], [/\bGDPR\b/g, "G D P R"], [/\bPDPL\b/g, "P D P L"],
  [/\bRTO\b/g, "R T O"], [/\bWRT\b/g, "W R T"], [/\bMTD\b/g, "M T D"], [/\bRPO\b/g, "R P O"],
  [/\bHTTP 429\b/g, "H T T P four twenty nine"], [/\bHTTP (\d{3})\b/g, "H T T P $1"], [/\bHTTP\b/g, "H T T P"],
  [/SARIF 2\.1\.0/g, "sarif two point one"], [/\bSOC\b/g, "S O C"], [/\bCNC (\d)(\d)(\d)\b/g, "C N C $1 $2$3"],
  [/\bF1\b/g, "F one"], [/0\.979/g, "zero point nine seven nine"], [/\bJSON\b/g, "jason"], [/\bPDF\b/g, "P D F"],
  [/\bID\b/g, "I D"], [/9\.3/g, "nine point three"], [/250 thousand/g, "two hundred and fifty thousand"],
];
const out = [];
for (const [v, d] of Object.entries(demos)) {
  d.scenes.forEach((sc, si) => sc.lines.forEach((text, li) => {
    let speak = text;
    for (const [re, rep] of RULES) speak = speak.replace(re, rep);
    out.push({ key: `${v}-${String(si).padStart(2, "0")}-${String(li).padStart(2, "0")}`, text, speak });
  }));
}
process.stdout.write(JSON.stringify(out, null, 1));
