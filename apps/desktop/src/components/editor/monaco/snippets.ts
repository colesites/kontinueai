// Built-in snippets: the React ones people know from VS Code's popular
// extensions (rafce, useState, clg, …) and a few for other languages.

import { monaco } from "./monaco";

type Snippet = { prefix: string; label: string; body: string };

/** "user-card.tsx" → "UserCard"; index files take their folder's name. */
export function componentName(path: string): string {
  const parts = path.split("/");
  let base = (parts.pop() ?? "").replace(/\.[^.]+$/, "").replace(/\.(test|spec|stories)$/, "");
  if (base === "index" && parts.length) base = parts[parts.length - 1];
  const words = base.replace(/([a-z\d])([A-Z])/g, "$1 $2").split(/[^A-Za-z\d]+/).filter(Boolean);
  const name = words.map((word) => word[0].toUpperCase() + word.slice(1)).join("");
  return /^[A-Za-z]/.test(name) ? name : "Component";
}

const N = "${1:NAME}";
const VIEW = "\treturn (\n\t\t<div>${2:$1}</div>\n\t)";

const REACT: Snippet[] = [
  { prefix: "rafce", label: "Arrow component, default export", body: `const ${N} = () => {\n${VIEW}\n}\n\nexport default $1$0` },
  { prefix: "rafc", label: "Arrow component, named export", body: `export const ${N} = () => {\n${VIEW}\n}$0` },
  { prefix: "rfce", label: "Function component, default export", body: `function ${N}() {\n${VIEW}\n}\n\nexport default $1$0` },
  { prefix: "rfc", label: "Function component", body: `export default function ${N}() {\n${VIEW}\n}$0` },
  { prefix: "rnfc", label: "Function component, named export", body: `export function ${N}() {\n${VIEW}\n}$0` },
  { prefix: "rmc", label: "Memoized component", body: `import { memo } from 'react'\n\nconst ${N} = memo(function $1() {\n${VIEW}\n})\n\nexport default $1$0` },
  { prefix: "usestate", label: "useState", body: "const [${1:state}, set${1/(.*)/${1:/capitalize}/}] = useState(${2:null})$0" },
  { prefix: "useeffect", label: "useEffect", body: "useEffect(() => {\n\t$1\n}, [$2])$0" },
  { prefix: "useeffectcleanup", label: "useEffect with cleanup", body: "useEffect(() => {\n\t$1\n\n\treturn () => {\n\t\t$2\n\t}\n}, [$3])$0" },
  { prefix: "usecallback", label: "useCallback", body: "const ${1:callback} = useCallback(($2) => {\n\t$3\n}, [$4])$0" },
  { prefix: "usememo", label: "useMemo", body: "const ${1:value} = useMemo(() => $2, [$3])$0" },
  { prefix: "useref", label: "useRef", body: "const ${1:ref} = useRef(${2:null})$0" },
  { prefix: "usecontext", label: "useContext", body: "const ${1:value} = useContext(${2:Context})$0" },
  { prefix: "usereducer", label: "useReducer", body: "const [${1:state}, dispatch] = useReducer(${2:reducer}, ${3:initialState})$0" },
  { prefix: "imr", label: "Import React", body: "import React from 'react'$0" },
  { prefix: "imrs", label: "Import useState", body: "import { useState } from 'react'$0" },
  { prefix: "imrse", label: "Import useState and useEffect", body: "import { useState, useEffect } from 'react'$0" },
];

const REACT_TS: Snippet[] = [
  {
    prefix: "tsrafce",
    label: "Arrow component with props, default export",
    body: `type Props = {\n\t$2\n}\n\nconst ${N} = ({ $3 }: Props) => {\n\treturn (\n\t\t<div>\${4:$1}</div>\n\t)\n}\n\nexport default $1$0`,
  },
  {
    prefix: "tsrfc",
    label: "Function component with props",
    body: `type Props = {\n\t$2\n}\n\nexport default function ${N}({ $3 }: Props) {\n\treturn (\n\t\t<div>\${4:$1}</div>\n\t)\n}$0`,
  },
];

const JS: Snippet[] = [
  { prefix: "clg", label: "console.log", body: "console.log($1)$0" },
  { prefix: "clo", label: "console.log with its name", body: "console.log('${1:value}', $1)$0" },
  { prefix: "cer", label: "console.error", body: "console.error($1)$0" },
  { prefix: "imp", label: "Import default", body: "import ${2:name} from '${1:module}'$0" },
  { prefix: "imd", label: "Import named", body: "import { $2 } from '${1:module}'$0" },
  { prefix: "ima", label: "Import everything", body: "import * as ${2:name} from '${1:module}'$0" },
  { prefix: "imn", label: "Import without a name", body: "import '${1:module}'$0" },
  { prefix: "exp", label: "Export default", body: "export default $1$0" },
  { prefix: "exd", label: "Export named from a module", body: "export { $2 } from '${1:module}'$0" },
  { prefix: "nfn", label: "Named arrow function", body: "const ${1:name} = ($2) => {\n\t$3\n}$0" },
  { prefix: "anfn", label: "Arrow function", body: "($1) => {\n\t$2\n}$0" },
  { prefix: "afn", label: "Async arrow function", body: "const ${1:name} = async ($2) => {\n\t$3\n}$0" },
  { prefix: "dob", label: "Destructure an object", body: "const { $2 } = ${1:object}$0" },
  { prefix: "dar", label: "Destructure an array", body: "const [$2] = ${1:array}$0" },
  { prefix: "fre", label: "forEach", body: "${1:items}.forEach((${2:item}) => {\n\t$3\n})$0" },
  { prefix: "fof", label: "for…of", body: "for (const ${2:item} of ${1:items}) {\n\t$3\n}$0" },
  { prefix: "forof", label: "for…of", body: "for (const ${2:item} of ${1:items}) {\n\t$3\n}$0" },
  { prefix: "fori", label: "for loop", body: "for (let ${1:i} = 0; $1 < ${2:items}.length; $1++) {\n\t$3\n}$0" },
  { prefix: "ife", label: "if / else", body: "if ($1) {\n\t$2\n} else {\n\t$3\n}$0" },
  { prefix: "swc", label: "switch", body: "switch (${1:value}) {\n\tcase ${2:one}:\n\t\t$3\n\t\tbreak\n\tdefault:\n\t\t$4\n}$0" },
  { prefix: "tryc", label: "try / catch", body: "try {\n\t$1\n} catch (error) {\n\t$2\n}$0" },
  { prefix: "sti", label: "setInterval", body: "setInterval(() => {\n\t$1\n}, ${2:1000})$0" },
  { prefix: "sto", label: "setTimeout", body: "setTimeout(() => {\n\t$1\n}, ${2:1000})$0" },
  { prefix: "prom", label: "new Promise", body: "new Promise((resolve, reject) => {\n\t$1\n})$0" },
  { prefix: "desc", label: "describe test block", body: "describe('$1', () => {\n\t$2\n})$0" },
  { prefix: "test", label: "test", body: "test('$1', () => {\n\t$2\n})$0" },
];

const BY_LANGUAGE: Record<string, Snippet[]> = {
  typescriptreact: [...REACT, ...REACT_TS, ...JS],
  javascript: [...REACT, ...JS],
  typescript: JS,
  python: [
    { prefix: "def", label: "Function", body: "def ${1:name}($2):\n\t${3:pass}$0" },
    { prefix: "class", label: "Class", body: "class ${1:Name}:\n\tdef __init__(self$2):\n\t\t${3:pass}$0" },
    { prefix: "ifmain", label: 'if __name__ == "__main__"', body: 'if __name__ == "__main__":\n\t${1:main()}$0' },
    { prefix: "tryex", label: "try / except", body: "try:\n\t$1\nexcept ${2:Exception} as error:\n\t$3$0" },
  ],
  rust: [
    { prefix: "fn", label: "Function", body: "fn ${1:name}($2) {\n\t$3\n}$0" },
    { prefix: "pfn", label: "Public function", body: "pub fn ${1:name}($2) {\n\t$3\n}$0" },
    { prefix: "tmod", label: "Test module", body: "#[cfg(test)]\nmod tests {\n\tuse super::*;\n\n\t#[test]\n\tfn ${1:works}() {\n\t\t$2\n\t}\n}$0" },
    { prefix: "derive", label: "#[derive]", body: "#[derive(${1:Debug, Clone})]$0" },
    { prefix: "impl", label: "impl block", body: "impl ${1:Type} {\n\t$2\n}$0" },
  ],
  go: [
    { prefix: "iferr", label: "if err != nil", body: "if err != nil {\n\treturn ${1:err}\n}$0" },
    { prefix: "func", label: "Function", body: "func ${1:name}($2) $3 {\n\t$4\n}$0" },
  ],
};

export function registerSnippets() {
  for (const [language, snippets] of Object.entries(BY_LANGUAGE)) {
    monaco.languages.registerCompletionItemProvider(language, {
      provideCompletionItems(model, position) {
        const word = model.getWordUntilPosition(position);
        const line = model.getLineContent(position.lineNumber).slice(0, word.startColumn - 1);
        // Not after a dot, inside a tag, a string or an import path.
        if (!word.word || /[.<\/"'`@#$\w-]$/.test(line)) return { suggestions: [] };
        const range = new monaco.Range(position.lineNumber, word.startColumn, position.lineNumber, word.endColumn);
        const name = componentName(model.uri.path);
        return {
          suggestions: snippets.map((snippet) => {
            const body = snippet.body.replaceAll("NAME", name);
            return {
              label: { label: snippet.prefix, description: snippet.label },
              kind: monaco.languages.CompletionItemKind.Snippet,
              insertText: body,
              insertTextRules: monaco.languages.CompletionItemInsertTextRule.InsertAsSnippet,
              documentation: { value: `\`\`\`${language}\n${preview(body)}\n\`\`\`` },
              // Typed in full, the snippet is what was meant.
              sortText: snippet.prefix === word.word ? "0" : "15",
              preselect: snippet.prefix === word.word,
              range,
            };
          }),
        };
      },
    });
  }
}

function preview(body: string) {
  let text = body;
  for (let i = 0; i < 3; i++) text = text.replace(/\$\{\d+:([^${}]*)\}/g, "$1");
  return text.replace(/\$\{[^}]*\}\}?|\$\d/g, "").replaceAll("\t", "  ");
}
