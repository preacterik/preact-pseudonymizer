// Smoke test of the browser build under Node (no network, same exports the
// page uses): node smoke.mjs dist/cdq-pseudonym.html
import { readFileSync } from "node:fs";
import { webcrypto } from "node:crypto";

const html = readFileSync(process.argv[2], "utf8");
const b64 = html.match(/const WASM_BASE64 = "([^"]+)"/)[1];
const bytes = Buffer.from(b64, "base64");
let inst;
({ instance: inst } = await WebAssembly.instantiate(bytes, {
  env: { cdq_random_fill(p, n) { webcrypto.getRandomValues(new Uint8Array(inst.exports.memory.buffer, p, n)); } },
}));
const w = inst.exports;
const imports = WebAssembly.Module.imports(new WebAssembly.Module(bytes));
if (imports.length !== 1 || imports[0].name !== "cdq_random_fill") throw new Error("unexpected imports: " + JSON.stringify(imports));
function call(req) {
  const enc = new TextEncoder().encode(JSON.stringify(req));
  const p = w.cdq_alloc(enc.length);
  new Uint8Array(w.memory.buffer, p, enc.length).set(enc);
  const out = w.cdq_run(p, enc.length);
  const len = new DataView(w.memory.buffer, out, 4).getUint32(0, true);
  return JSON.parse(new TextDecoder().decode(new Uint8Array(w.memory.buffer, out + 4, len)));
}
const extract = "mrn,first_name,dob,event_type,event_date,event_code\nSYN-1,Testa,1950-02-03,diagnosis,2025-01-10,E11.9\nSYN-1,Testa,1950-02-03,lab,2025-02-01,4548-4\n";
const d = call({ op: "deidentify", extract, key: null, passphrase: "a long test passphrase", as_of: "2025-06-30", today: "2026-01-01", format: "json" });
if (!d.ok) throw new Error(d.error);
const req = JSON.parse(d.output);
const p = req.patients[0];
if (!/^pid_[0-9a-f]{32}$/.test(p.patient_id) || p.as_of_day_offset !== 171 || p.events[1].day_offset !== 22) throw new Error("bad output " + d.output);
if (d.output.includes("SYN-1") || d.output.includes("Testa") || d.output.includes("1950")) throw new Error("identifier leaked");
if (d.key.includes("SYN-1")) throw new Error("key not encrypted");
const spec = "mrn,event_type,event_date,department,provider_type,provider\nSYN-1,encounter,2025-01-10,Cardiology Clinic,NP,Dr Testa\n";
for (const drop of [false, true]) {
  const s = call({ op: "deidentify", extract: spec, key: null, passphrase: null, as_of: "2025-06-30", today: "2026-01-01", format: "json", drop_specialty_columns: drop });
  if (!s.ok) throw new Error(s.error);
  const ev = JSON.parse(s.output).patients[0].events[0];
  if (s.output.includes("Testa") || !s.report.columns_dropped.includes("provider")) throw new Error("provider column kept " + s.output);
  if (ev.department !== (drop ? undefined : "Cardiology Clinic") || ev.provider_type !== (drop ? undefined : "NP")) throw new Error("specialty columns, drop=" + drop + ": " + s.output);
}
const kept = "mrn,event_type,event_date,Facility Type,first_name\nSYN-1,encounter,2025-01-10,clinic,Testa\n";
for (const keep of ["facility_type", ["Facility Type"]]) {
  const k = call({ op: "deidentify", extract: kept, key: null, passphrase: null, as_of: "2025-06-30", today: "2026-01-01", format: "json", keep });
  if (!k.ok || JSON.parse(k.output).patients[0].events[0]["Facility Type"] !== "clinic" || !/Warning: columns kept as is: Facility Type/.test(k.warning) || k.output.includes("Testa")) throw new Error("keep failed " + JSON.stringify(k));
}
const refused = call({ op: "deidentify", extract: kept, key: null, passphrase: null, as_of: "2025-06-30", today: "2026-01-01", format: "json", keep: "Facility Type, first_name" });
if (refused.ok || !refused.error.includes("first_name")) throw new Error("name column kept " + JSON.stringify(refused));
const meds = "mrn,event_type,event_date,Days Supply,uom,result_value\nSYN-1,medication,2025-01-10,90.0,,\nSYN-1,medication,2025-04-10,ask Testa,,\nSYN-1,lab,2025-04-11,,pg/mL,950\nSYN-1,lab,2025-04-12,,call Testa at 555-010-0100,950\n";
for (const keep of [undefined, "days_supply, result_unit"]) {
  const m = call({ op: "deidentify", extract: meds, key: null, passphrase: null, as_of: "2025-06-30", today: "2026-01-01", format: "json", keep });
  if (!m.ok) throw new Error(m.error);
  const ev = JSON.parse(m.output).patients[0].events;
  if (ev[0].days_supply !== 90 || "days_supply" in ev[1] || ev[2].result_unit !== "pg/mL" || "result_unit" in ev[3] || m.output.includes("Testa") || m.report.days_supply_dropped !== 1 || m.warning !== null) throw new Error("days supply and unit, keep=" + keep + ": " + JSON.stringify(m));
}
const died = call({ op: "deidentify", extract: "mrn,event_type,event_date,deceased\nSYN-1,visit,2025-01-10,no\nSYN-1,visit,2025-02-10,Yes\nSYN-2,visit,2025-01-10,2025-03-04\n", key: null, passphrase: null, as_of: "2025-06-30", today: "2026-01-01", format: "json" });
if (!died.ok) throw new Error(died.error);
const [one, two] = JSON.parse(died.output).patients;
if (one.patient_context?.deceased !== true || two.patient_context?.deceased !== undefined || died.report.deceased_dropped !== 1 || died.output.includes("03-04")) throw new Error("deceased " + JSON.stringify(died));
if (d.warning !== null) throw new Error("warning without kept columns");
const response = { step_statuses: [{ patient_id: p.patient_id, actual_day_offset: 22 }] };
const r = call({ op: "rematch", input: JSON.stringify(response), format: "json", key: d.key, passphrase: "a long test passphrase" });
if (!r.ok || r.matched !== 1) throw new Error("rematch failed " + JSON.stringify(r));
const row = JSON.parse(r.output).step_statuses[0];
if (row.mrn !== "SYN-1" || row.actual_date !== "2025-02-01") throw new Error("bad rematch " + r.output);
console.log("wasm smoke test ok: imports =", imports.map(i => i.module + "." + i.name).join(","));
