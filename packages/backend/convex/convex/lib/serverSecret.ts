/** Only our own web server knows this. It proves a call came through the server,
 *  which has already checked the person's plan with Clerk. */
export function requireServerSecret(secret: string) {
	const expected = process.env.KODE_SERVER_SECRET;
	if (!expected || secret !== expected) throw new Error("Unauthorized");
}
