import { X } from "lucide-react";
import { useState } from "react";
import { useTranslation } from "react-i18next";

const formats = [
  { extension: "sigcap", name: "SigPilot Capture" },
  { extension: "sal", name: "Saleae Logic 2" },
  { extension: "sr", name: "PulseView / sigrok" },
  { extension: "vcd", name: "GTKWave / VCD" },
  { extension: "pxl", name: "SigPilot Legacy Project" },
];

export function CaptureSaveDialog({ name, onSave, onClose }: {
  name: string;
  onSave: (filename: string) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation("remote");
  const [filename, setFilename] = useState(name || "capture");
  const [extension, setExtension] = useState("sigcap");
  const base = filename.trim().replace(/\.(pxl|sigcap|sal|sr|vcd)$/i, "");
  const valid = Boolean(base) && !/[\\/]/.test(base);
  return (
    <div className="preferencesBackdrop" onPointerDown={(event) => { if (event.target === event.currentTarget) onClose(); }}>
      <form className="preferencesDialog captureSaveDialog" role="dialog" aria-modal="true" aria-labelledby="capture-save-title"
        onKeyDown={(event) => { if (event.key === "Escape") { event.stopPropagation(); onClose(); } }}
        onSubmit={(event) => { event.preventDefault(); if (valid) onSave(`${base}.${extension}`); }}>
        <header className="preferencesHeader">
          <h2 id="capture-save-title">{t("saveDialogTitle")}</h2>
          <button type="button" onClick={onClose} aria-label={t("cancel")}><X size={18} /></button>
        </header>
        <div className="preferencesContent">
          <label className="stack-field">
            <span>{t("captureFileName")}</span>
            <input autoFocus name="filename" maxLength={180} value={filename} onChange={(event) => setFilename(event.target.value)} required />
          </label>
          <label className="stack-field">
            <span>{t("captureFileFormat")}</span>
            <select name="format" value={extension} onChange={(event) => setExtension(event.target.value)}>
              {formats.map((format) => <option key={format.extension} value={format.extension}>{format.name} (.{format.extension})</option>)}
            </select>
          </label>
          <footer className="trimDialogActions">
            <button className="trimDialogButton transparent" type="button" onClick={onClose}>{t("cancel")}</button>
            <button className="trimDialogButton primary" type="submit" disabled={!valid}>{t("downloadFile")}</button>
          </footer>
        </div>
      </form>
    </div>
  );
}
