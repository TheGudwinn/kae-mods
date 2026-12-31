import { useState } from "react";
import { useTranslation } from "react-i18next";
import Select from "../../components/Select";
import { call, type Finding } from "../../lib/api";
import type { Compat, CompatReport } from "../../lib/compat";
import { PROBLEMS, type Problem, type Step } from "../../lib/errorFix";
import { humanizeError } from "../../lib/format";

type Props = { compat: Compat; nameOf: (file: string) => string; onChanged: () => void; onSearch: () => void };

export default function ErrorFix({ compat, nameOf, onChanged, onSearch }: Props) {
  const { t } = useTranslation();
  const [picked, setPicked] = useState<Problem | null>(null);
  const [working, setWorking] = useState(false);
  const [chosen, setChosen] = useState("");
  const [lines, setLines] = useState<string[] | null>(null);
  const [error, setError] = useState<string | null>(null);

  const names = (files: string[]) => [...new Set(files.map(nameOf))].join(", ");

  /** Does one step; the line says what changed, null when there was nothing to do. */
  const run = async (step: Step): Promise<string | null> => {
    if (step === "repair") {
      const r = await compat.fix();
      return r.fixed.length > 0 ? t("fixes.byError.repaired", { list: names(r.fixed) }) : null;
    }
    if (step === "off:hud") {
      const report = await call<CompatReport>("scan_compat");
      const files = [...new Set(report.data.filter((d) => d.kind === "hud_old").map((d) => d.file))];
      if (files.length === 0) return null;
      await call("apply_fix", { fix: "disable", items: files });
      return t("fixes.byError.off", { list: names(files) });
    }
    const findings = await call<Finding[]>("run_checks");
    const kind = step === "gameinfo" ? null : step === "autoexec" ? "autoexec_camera" : step.slice(4);
    const f = findings.find((x) => (kind ? x.kind === kind : x.fix === "patch_gameinfo"));
    if (!f?.fix) return null;
    await call("apply_fix", { fix: f.fix, items: f.items });
    if (step === "gameinfo") return t("fixes.byError.gameinfo");
    return step === "autoexec" ? t("fixes.byError.autoexec") : t("fixes.byError.off", { list: names(f.items) });
  };

  const fix = async (p: Problem) => {
    setPicked(p);
    setWorking(true);
    setLines(null);
    setError(null);
    const done: string[] = [];
    try {
      for (const step of p.steps) {
        const line = await run(step);
        if (line) done.push(line);
      }
      if (done.length === 0 && p.last) {
        const line = await run(p.last);
        if (line) done.push(line);
      }
      setLines(done);
    } catch (e) {
      setLines(done.length > 0 ? done : null);
      setError(humanizeError(t, e));
    } finally {
      setWorking(false);
      onChanged();
      void compat.scan();
    }
  };

  return (
    <section className="block">
      <h2 className="block-title">{t("fixes.byError.title")}</h2>
      <p className="note">{t("fixes.byError.text")}</p>
      <div className="by-error">
        <Select
          value={chosen}
          label={t("fixes.byError.title")}
          options={[{ value: "", label: t("fixes.byError.choose") }, ...PROBLEMS.map((p) => ({ value: p.id, label: p.message ? `«${p.message}»` : t(`fixes.byError.${p.id}`) }))]}
          onChange={setChosen}
        />
        <button className="btn" disabled={working || !chosen} onClick={() => void fix(PROBLEMS.find((p) => p.id === chosen)!)}>
          {t("fixes.byError.go")}
        </button>
      </div>
      {picked && (
        <div className="notice" role="status">
          <b>{picked.message ? `«${picked.message}» · ${t(`fixes.byError.${picked.id}`)}` : t(`fixes.byError.${picked.id}`)}</b>
          {working && <span>{t("fixes.byError.working")}</span>}
          {lines?.map((l) => (
            <span key={l}>{l}</span>
          ))}
          {lines && !error && <span>{t(lines.length > 0 ? "fixes.byError.tryIt" : "fixes.byError.nothing")}</span>}
          {error && <span className="form-error">{error}</span>}
          {!working && (
            <button className="btn btn-sm" onClick={onSearch}>
              {t("fixes.byError.search")}
            </button>
          )}
        </div>
      )}
    </section>
  );
}
