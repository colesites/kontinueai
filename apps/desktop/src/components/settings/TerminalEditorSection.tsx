// Settings, Terminal and editor: how both look and behave.

import { setEditorPref, useEditorPrefs } from "@/components/editor/monaco/prefs";
import { Switch } from "@/components/ui/switch";
import { updateSettings, useAppSettings } from "@/lib/app-settings";
import { Card, Row, Segmented, Select } from "./settings-ui";

const sizes = (from: number, to: number) => Array.from({ length: to - from + 1 }, (_, index) => ({ value: String(from + index), label: `${from + index} px` }));

export function TerminalEditorSection() {
  const settings = useAppSettings();
  const editor = useEditorPrefs();
  return (
    <>
      <Card title="Terminal">
        <Row label="Text size">
          <Select value={String(settings.terminalFontSize)} options={sizes(10, 20)} onChange={(size) => updateSettings({ terminalFontSize: Number(size) })} minWidth={110} />
        </Row>
        <Row label="Cursor">
          <Segmented
            value={settings.terminalCursor}
            options={[
              { value: "block", label: "Block" },
              { value: "bar", label: "Bar" },
              { value: "underline", label: "Underline" },
            ]}
            onChange={(terminalCursor) => updateSettings({ terminalCursor })}
          />
        </Row>
        <Row label="Copy on select" description="Text you select goes to the clipboard.">
          <Switch checked={settings.terminalCopyOnSelect} onCheckedChange={(terminalCopyOnSelect) => updateSettings({ terminalCopyOnSelect })} />
        </Row>
        <Row label="Scrollback" description="Lines kept above the screen in each terminal.">
          <Select
            value={String(settings.terminalScrollback)}
            options={[1000, 5000, 20_000, 100_000].map((lines) => ({ value: String(lines), label: lines.toLocaleString() }))}
            onChange={(lines) => updateSettings({ terminalScrollback: Number(lines) })}
            minWidth={110}
          />
        </Row>
      </Card>
      <Card title="Editor">
        <Row label="Text size">
          <Select value={String(Math.floor(editor.fontSize))} options={sizes(10, 20)} onChange={(size) => setEditorPref("fontSize", Number(size))} minWidth={110} />
        </Row>
        <Row label="Format on save" description="With the project's own formatter when it has one.">
          <Switch checked={editor.formatOnSave} onCheckedChange={(on) => setEditorPref("formatOnSave", on)} />
        </Row>
        <Row label="Close tags" description="Typing > adds the closing tag. Renaming one end renames the other.">
          <Switch checked={editor.autoCloseTags} onCheckedChange={(on) => setEditorPref("autoCloseTags", on)} />
        </Row>
        <Row label="Wrap long lines">
          <Switch checked={editor.wordWrap} onCheckedChange={(on) => setEditorPref("wordWrap", on)} />
        </Row>
        <Row label="Minimap">
          <Switch checked={editor.minimap} onCheckedChange={(on) => setEditorPref("minimap", on)} />
        </Row>
        <Row label="Show spaces and tabs">
          <Switch checked={editor.whitespace} onCheckedChange={(on) => setEditorPref("whitespace", on)} />
        </Row>
      </Card>
    </>
  );
}
