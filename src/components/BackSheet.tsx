import { useStore } from "../lib/store";
import { Button, Modal } from "./ui";

/** Retry (or an edited message) in a session whose last answer changed files:
 *  put them back first, or keep them? */
export function BackSheet() {
  const ask = useStore((s) => s.askBack);
  const files = ask ? [...ask.back, ...ask.removed] : [];
  const shown = files.slice(0, 6);
  return (
    <Modal open={!!ask} onClose={() => ask?.answer("cancel")} width={440}>
      <div className="sheet">
        <div className="sheet-head">
          <h3>{files.length === 1 ? "That answer changed a file" : `That answer changed ${files.length} files`}</h3>
        </div>
        <p className="sheet-text">Put the folder back as it was before that answer? Changes you made there since then go too. You can undo it.</p>
        <ul className="back-files">
          {shown.map((f) => (
            <li key={f}>{f}</li>
          ))}
          {files.length > shown.length && <li className="more">and {files.length - shown.length} more</li>}
        </ul>
        <div className="sheet-actions">
          <Button variant="ghost" onClick={() => ask?.answer("cancel")}>
            Cancel
          </Button>
          <span className="tool-fill" />
          <Button onClick={() => ask?.answer("keep")}>Keep the changes</Button>
          <Button variant="primary" autoFocus onClick={() => ask?.answer("back")}>
            Put them back
          </Button>
        </div>
      </div>
    </Modal>
  );
}
