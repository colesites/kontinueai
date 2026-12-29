// A short yes or no to what the assistant suggested. Anything longer, or
// anything that could mean something else, goes to the model instead.
const YES =
	/^(yes|yep|yeah|yup|ok|okay|sure|please do|do it|go|go ahead|go for it|sounds good|approved?|yes please|yes,? do it|yes,? go ahead|ok,? do it|sure,? go ahead)$/;
const ALL = /^((yes|ok|okay|sure),? )?(do )?(both|all|all of (them|it)|everything|them all)$/;
const NO = /^(no|nope|nah|no thanks|no thank you|don'?t|don'?t do it|skip|skip it|not now|leave it|cancel|dismiss)$/;

/** What the words mean for the suggestions that wait, or null. */
export function answerTo(text: string, waiting: number): "yes" | "no" | null {
	if (waiting === 0) return null;
	const said = text.trim().toLowerCase().replace(/[’]/g, "'").replace(/[.!]+$/, "").replace(/\s+/g, " ");
	if (NO.test(said)) return "no";
	// "Yes" to one is clear. To several it isn't, unless you say all of them.
	if (YES.test(said)) return waiting === 1 ? "yes" : null;
	return waiting > 1 && ALL.test(said) ? "yes" : null;
}
