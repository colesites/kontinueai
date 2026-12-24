import { Braces, File, FileCode2, FileImage, FileLock2, FileText, FileType2, Film, Music, Terminal } from "lucide-react";
import type { ComponentProps } from "react";

const BY_EXTENSION: Record<string, typeof File> = Object.fromEntries(
  (
    [
      [FileCode2, "ts tsx js jsx mjs cjs mts cts rs py go rb java kt swift c h cc cpp hpp cs php vue svelte astro html css scss sass less sql graphql gql lua dart ex exs zig"],
      [Braces, "json jsonc json5 yaml yml toml xml plist"],
      [FileText, "md mdx markdown txt rst log csv tsv pdf doc docx"],
      [FileImage, "png jpg jpeg gif webp avif bmp ico svg icns heic tiff"],
      [FileType2, "ttf otf woff woff2"],
      [Film, "mp4 webm mov m4v"],
      [Music, "mp3 wav ogg m4a flac aac"],
      [Terminal, "sh zsh bash fish ps1 bat cmd"],
      [FileLock2, "lock lockb pem key crt"],
    ] as const
  ).flatMap(([icon, names]) => names.split(" ").map((name) => [name, icon])),
);

export const extensionOf = (path: string) => /\.([a-z0-9]+)$/i.exec(path)?.[1].toLowerCase() ?? "";

export function FileIcon({ path, ...props }: { path: string } & ComponentProps<typeof File>) {
  const Icon = BY_EXTENSION[extensionOf(path)] ?? File;
  return <Icon size={13} strokeWidth={1.6} {...props} />;
}
