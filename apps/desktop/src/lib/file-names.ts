// Names for copies.

export const intoFolder = (dir: string, name: string) => (dir ? `${dir}/${name}` : name);

/** `name`, or "name copy.ts", "name copy 2.ts"… when it is taken. Case is ignored, as macOS and Windows disks do. */
export function freeName(name: string, taken: string[]): string {
  const used = new Set(taken.map((item) => item.toLowerCase()));
  if (!used.has(name.toLowerCase())) return name;
  const dot = name.lastIndexOf(".");
  const [stem, extension] = dot > 0 ? [name.slice(0, dot), name.slice(dot)] : [name, ""];
  const base = stem.replace(/ copy(?: \d+)?$/, "");
  for (let count = 1; ; count += 1) {
    const next = `${base} copy${count > 1 ? ` ${count}` : ""}${extension}`;
    if (!used.has(next.toLowerCase())) return next;
  }
}
