/** One line of plain text where `code` in backticks reads as code. */
export function InlineCode({ children }: { children: string }) {
  return children.split(/`([^`\n]+)`/).map((part, index) =>
    index % 2 ? (
      // biome-ignore lint/suspicious/noArrayIndexKey: the text is split once and never reordered
      <code key={index} className="rounded-[5px] bg-hover px-1 py-px font-mono text-[0.92em] [overflow-wrap:anywhere]">
        {part}
      </code>
    ) : (
      part
    ),
  );
}
