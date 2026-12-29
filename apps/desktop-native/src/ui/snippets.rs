// The snippets of the original editor (snippets.ts), and how one is filled in.

type Snippet = (&'static str, &'static str, &'static str);

#[rustfmt::skip]
const REACT: &[Snippet] = &[
    ("rafce", "Arrow component, default export", "const ${1:NAME} = () => {\n\treturn (\n\t\t<div>${2:$1}</div>\n\t)\n}\n\nexport default $1$0"),
    ("rafc", "Arrow component, named export", "export const ${1:NAME} = () => {\n\treturn (\n\t\t<div>${2:$1}</div>\n\t)\n}$0"),
    ("rfce", "Function component, default export", "function ${1:NAME}() {\n\treturn (\n\t\t<div>${2:$1}</div>\n\t)\n}\n\nexport default $1$0"),
    ("rfc", "Function component", "export default function ${1:NAME}() {\n\treturn (\n\t\t<div>${2:$1}</div>\n\t)\n}$0"),
    ("rnfc", "Function component, named export", "export function ${1:NAME}() {\n\treturn (\n\t\t<div>${2:$1}</div>\n\t)\n}$0"),
    ("rmc", "Memoized component", "import { memo } from 'react'\n\nvar ${1:NAME} = memo(function $1() {\n\treturn (\n\t\t<div>${2:$1}</div>\n\t)\n})\n\nexport default $1$0"),
    ("usestate", "useState", "const [${1:state}, set${1/(.*)/${1:/capitalize}/}] = useState(${2:null})$0"),
    ("useeffect", "useEffect", "useEffect(() => {\n\t$1\n}, [$2])$0"),
    ("useeffectcleanup", "useEffect with cleanup", "useEffect(() => {\n\t$1\n\n\treturn () => {\n\t\t$2\n\t}\n}, [$3])$0"),
    ("usecallback", "useCallback", "const ${1:callback} = useCallback(($2) => {\n\t$3\n}, [$4])$0"),
    ("usememo", "useMemo", "const ${1:value} = useMemo(() => $2, [$3])$0"),
    ("useref", "useRef", "const ${1:ref} = useRef(${2:null})$0"),
    ("usecontext", "useContext", "const ${1:value} = useContext(${2:Context})$0"),
    ("usereducer", "useReducer", "const [${1:state}, dispatch] = useReducer(${2:reducer}, ${3:initialState})$0"),
    ("imr", "Import React", "import React from 'react'$0"),
    ("imrs", "Import useState", "import { useState } from 'react'$0"),
    ("imrse", "Import useState and useEffect", "import { useState, useEffect } from 'react'$0"),
];
#[rustfmt::skip]
const REACT_TS: &[Snippet] = &[
    ("tsrafce", "Arrow component with props, default export", "type Props = {\n\t$2\n}\n\nvar ${1:NAME} = ({ $3 }: Props) => {\n\treturn (\n\t\t<div>${4:$1}</div>\n\t)\n}\n\nexport default $1$0"),
    ("tsrfc", "Function component with props", "type Props = {\n\t$2\n}\n\nexport default function ${1:NAME}({ $3 }: Props) {\n\treturn (\n\t\t<div>${4:$1}</div>\n\t)\n}$0"),
];
#[rustfmt::skip]
const JS: &[Snippet] = &[
    ("clg", "console.log", "console.log($1)$0"),
    ("clo", "console.log with its name", "console.log('${1:value}', $1)$0"),
    ("cer", "console.error", "console.error($1)$0"),
    ("imp", "Import default", "import ${2:name} from '${1:module}'$0"),
    ("imd", "Import named", "import { $2 } from '${1:module}'$0"),
    ("ima", "Import everything", "import * as ${2:name} from '${1:module}'$0"),
    ("imn", "Import without a name", "import '${1:module}'$0"),
    ("exp", "Export default", "export default $1$0"),
    ("exd", "Export named from a module", "export { $2 } from '${1:module}'$0"),
    ("nfn", "Named arrow function", "const ${1:name} = ($2) => {\n\t$3\n}$0"),
    ("anfn", "Arrow function", "($1) => {\n\t$2\n}$0"),
    ("afn", "Async arrow function", "const ${1:name} = async ($2) => {\n\t$3\n}$0"),
    ("dob", "Destructure an object", "const { $2 } = ${1:object}$0"),
    ("dar", "Destructure an array", "const [$2] = ${1:array}$0"),
    ("fre", "forEach", "${1:items}.forEach((${2:item}) => {\n\t$3\n})$0"),
    ("fof", "for…of", "for (const ${2:item} of ${1:items}) {\n\t$3\n}$0"),
    ("forof", "for…of", "for (const ${2:item} of ${1:items}) {\n\t$3\n}$0"),
    ("fori", "for loop", "for (let ${1:i} = 0; $1 < ${2:items}.length; $1++) {\n\t$3\n}$0"),
    ("ife", "if / else", "if ($1) {\n\t$2\n} else {\n\t$3\n}$0"),
    ("swc", "switch", "switch (${1:value}) {\n\tcase ${2:one}:\n\t\t$3\n\t\tbreak\n\tdefault:\n\t\t$4\n}$0"),
    ("tryc", "try / catch", "try {\n\t$1\n} catch (error) {\n\t$2\n}$0"),
    ("sti", "setInterval", "setInterval(() => {\n\t$1\n}, ${2:1000})$0"),
    ("sto", "setTimeout", "setTimeout(() => {\n\t$1\n}, ${2:1000})$0"),
    ("prom", "new Promise", "new Promise((resolve, reject) => {\n\t$1\n})$0"),
    ("desc", "describe test block", "describe('$1', () => {\n\t$2\n})$0"),
    ("test", "test", "test('$1', () => {\n\t$2\n})$0"),
];
#[rustfmt::skip]
const PYTHON: &[Snippet] = &[
    ("def", "Function", "def ${1:name}($2):\n\t${3:pass}$0"),
    ("class", "Class", "class ${1:Name}:\n\tdef __init__(self$2):\n\t\t${3:pass}$0"),
    ("ifmain", "if __name__ == \"__main__\"", "if __name__ == \"__main__\":\n\t${1:main()}$0"),
    ("tryex", "try / except", "try:\n\t$1\nexcept ${2:Exception} as error:\n\t$3$0"),
];
#[rustfmt::skip]
const RUST: &[Snippet] = &[
    ("fn", "Function", "fn ${1:name}($2) {\n\t$3\n}$0"),
    ("pfn", "Public function", "pub fn ${1:name}($2) {\n\t$3\n}$0"),
    ("tmod", "Test module", "#[cfg(test)]\nmod tests {\n\tuse super::*;\n\n\t#[test]\n\tfn ${1:works}() {\n\t\t$2\n\t}\n}$0"),
    ("derive", "#[derive]", "#[derive(${1:Debug, Clone})]$0"),
    ("impl", "impl block", "impl ${1:Type} {\n\t$2\n}$0"),
];
#[rustfmt::skip]
const GO: &[Snippet] = &[
    ("iferr", "if err != nil", "if err != nil {\n\treturn ${1:err}\n}$0"),
    ("func", "Function", "func ${1:name}($2) $3 {\n\t$4\n}$0"),
];

pub fn of(language: &str) -> impl Iterator<Item = Snippet> {
    let lists: &[&[Snippet]] = match language { "typescriptreact" => &[REACT, REACT_TS, JS], "javascript" => &[REACT, JS], "typescript" => &[JS], "python" => &[PYTHON], "rust" => &[RUST], "go" => &[GO], _ => &[] };
    lists.iter().flat_map(|list| list.iter().copied())
}

/// "user-card.tsx" → "UserCard"; an index file takes its folder's name.
fn component(path: &str) -> String {
    let mut parts: Vec<&str> = path.split('/').collect();
    let mut base = parts.pop().unwrap_or_default().rsplit_once('.').map_or(path, |(name, _)| name).to_string();
    for end in [".test", ".spec", ".stories"] { if let Some(cut) = base.strip_suffix(end) { base = cut.into(); } }
    if base == "index" { if let Some(folder) = parts.last() { base = folder.to_string(); } }
    let name: String = base.split(|c: char| !c.is_ascii_alphanumeric()).filter(|word| !word.is_empty()).map(|word| word[..1].to_uppercase() + &word[1..]).collect();
    if name.starts_with(|c: char| c.is_ascii_alphabetic()) { name } else { "Component".into() }
}

/// The text of a snippet, and the part of it to select: its first blank.
pub fn fill(body: &str, path: &str, lead: &str, unit: &str) -> (String, Option<(usize, usize)>) {
    let body = body.replace("NAME", &component(path));
    // What each blank stands for, from the places that say so.
    let named = regex::Regex::new(r"\$\{(\d+):([^${}]*(?:\$\d)?[^{}]*)\}").expect("a fixed pattern");
    let plain = regex::Regex::new(r"\$\{(\d+)/[^}]*\{1:/capitalize\}/\}|\$(\d+)").expect("a fixed pattern");
    let mut values = std::collections::HashMap::new();
    let named = |body: &str| named.captures_iter(body).filter(|found| !found[2].starts_with('/')).filter_map(|found| Some((found.get(0)?.range(), found[1].to_string(), found[2].to_string()))).collect::<Vec<_>>();
    for (_, n, value) in named(&body) { values.entry(n).or_insert(value); }
    let first = ["1", "2", "3", "4"].into_iter().find(|n| body.contains(&format!("${n}")) || body.contains(&format!("${{{n}")));
    let (mut out, mut from, mut stop) = (String::new(), 0, None);
    let mut spots: Vec<(usize, usize, String, bool)> = named(&body).into_iter().map(|(at, n, _)| (at.start, at.end, n, false)).collect();
    for found in plain.captures_iter(&body) {
        let (Some(all), Some(n)) = (found.get(0), found.get(1).or(found.get(2))) else { continue };
        if !spots.iter().any(|(start, end, ..)| *start <= all.start() && all.end() <= *end) { spots.push((all.start(), all.end(), n.as_str().into(), found.get(1).is_some())); }
    }
    spots.sort();
    for (start, end, n, capital) in spots {
        out.push_str(&body[from..start]);
        from = end;
        let mut value = values.get(&n).cloned().unwrap_or_default();
        if let Some(other) = value.strip_prefix('$') { value = values.get(other).cloned().unwrap_or_default(); }
        if capital && !value.is_empty() { value = value[..1].to_uppercase() + &value[1..]; }
        if stop.is_none() && Some(n.as_str()) == first { stop = Some((out.len(), out.len() + value.len())); }
        out.push_str(&value);
    }
    out.push_str(&body[from..]);
    // Indents grow, so the blank moves with what is before it.
    let laid = |text: &str| text.replace('\n', &format!("\n{lead}")).replace('\t', unit);
    let stop = stop.map(|(a, b)| { let start = laid(&out[..a]).len(); (start, start + laid(&out[a..b]).len()) });
    (laid(&out), stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snippet_is_filled_in_at_its_place() {
        let body = |name: &str| of("typescriptreact").find(|one| one.0 == name).unwrap().2;
        let (text, stop) = fill(body("rfc"), "src/user-card.tsx", "", "  ");
        assert_eq!(text, "export default function UserCard() {\n  return (\n    <div>UserCard</div>\n  )\n}");
        assert_eq!(&text[stop.unwrap().0..stop.unwrap().1], "UserCard");
        assert_eq!(fill(body("usestate"), "a.tsx", "", "\t").0, "const [state, setState] = useState(null)");
        assert_eq!(fill(body("nfn"), "a.ts", "  ", "\t"), ("const name = () => {\n  \t\n  }".into(), Some((6, 10))));
        assert_eq!((component("ui/index.tsx"), component("404.tsx")), ("Ui".into(), "Component".into()));
    }
}
