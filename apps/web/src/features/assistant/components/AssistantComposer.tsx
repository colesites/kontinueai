"use client";

import { cn } from "@repo/ui/lib/utils";
import { ArrowUp, CornerUpLeft, Mic, Square, X } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { useSpeechInput } from "../../chat/hooks/use-speech-input";

export function AssistantComposer({
	about,
	onAboutClear,
	onSend,
	onStop,
	running,
	disabled,
}: {
	/** The message you answer, in a few words. */
	about: string | null;
	onAboutClear: () => void;
	onSend: (text: string) => Promise<boolean>;
	/** Stops the answer that is being written, if there is one. */
	onStop: () => void;
	running: boolean;
	disabled?: boolean;
}) {
	const [text, setText] = useState("");
	const field = useRef<HTMLTextAreaElement>(null);
	const { isListening, speechSupported, toggleListening, stopListening } =
		useSpeechInput({ inputValue: text, setInputValue: setText });

	// biome-ignore lint/correctness/useExhaustiveDependencies: grows with the text
	useEffect(() => {
		const box = field.current;
		if (!box) return;
		box.style.height = "auto";
		box.style.height = `${Math.min(box.scrollHeight, 220)}px`;
	}, [text]);
	useEffect(() => {
		if (about) field.current?.focus();
	}, [about]);

	const send = async () => {
		const words = text.trim();
		if (!words || disabled) return;
		if (isListening) stopListening();
		setText("");
		// What you wrote comes back when it couldn't be sent.
		if (!(await onSend(words))) setText((now) => now || words);
	};
	const empty = !text.trim();
	return (
		<div className="glow-rail glass relative rounded-[26px] bg-background/45 p-2.5 backdrop-blur-3xl">
			{about ? (
				<div className="mb-1 flex items-center gap-2 rounded-2xl bg-foreground/5 py-1.5 pl-3 pr-1.5 text-xs text-muted-foreground">
					<CornerUpLeft className="size-3.5 shrink-0" />
					<span className="min-w-0 flex-1 truncate">{about}</span>
					<button
						type="button"
						aria-label="Don't answer this message"
						title="Don't answer this message"
						onClick={onAboutClear}
						className="rounded-full p-1 hover:bg-foreground/8 hover:text-foreground"
					>
						<X className="size-3.5" />
					</button>
				</div>
			) : null}
			<div className="flex items-end gap-1.5">
				<textarea
					ref={field}
					value={text}
					onChange={(event) => setText(event.target.value)}
					onKeyDown={(event) => {
						if (event.key === "Escape" && about) onAboutClear();
						if (
							event.key === "Enter" &&
							!event.shiftKey &&
							!event.nativeEvent.isComposing
						) {
							event.preventDefault();
							void send();
						}
					}}
					rows={1}
					disabled={disabled}
					aria-label="Message your assistant"
					placeholder={isListening ? "Listening" : "Message your assistant"}
					className="max-h-55 min-h-9 w-full resize-none bg-transparent px-3 py-2 text-[14.5px] outline-none placeholder:text-muted-foreground/70 disabled:opacity-60"
				/>
				{speechSupported ? (
					<button
						type="button"
						aria-label={isListening ? "Stop listening" : "Speak"}
						title={isListening ? "Stop listening" : "Speak"}
						onClick={toggleListening}
						className={cn(
							"flex size-9 shrink-0 items-center justify-center rounded-full text-muted-foreground transition-colors hover:bg-foreground/8 hover:text-foreground",
							isListening && "bg-foreground/10 text-foreground",
						)}
					>
						<Mic className="size-4" />
					</button>
				) : null}
				{running && empty ? (
					<button
						type="button"
						aria-label="Stop"
						title="Stop"
						onClick={onStop}
						className="flex size-9 shrink-0 items-center justify-center rounded-full bg-foreground text-background"
					>
						<Square className="size-3 fill-current" />
					</button>
				) : (
					<button
						type="button"
						aria-label="Send"
						title="Send"
						disabled={empty || disabled}
						onClick={() => void send()}
						className="flex size-9 shrink-0 items-center justify-center rounded-full bg-foreground text-background transition-opacity disabled:opacity-30"
					>
						<ArrowUp className="size-4" />
					</button>
				)}
			</div>
		</div>
	);
}
