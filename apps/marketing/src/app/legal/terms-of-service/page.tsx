import type { Metadata } from "swift-rust";
import { pageMetadata } from "@/lib/metadata";

export const metadata: Metadata = pageMetadata({
	title: "Kontinue AI Terms of Service",
	description:
		"Terms governing use of Kontinue AI, subscriptions, user content, external AI providers and connected services.",
	path: "/legal/terms-of-service",
});

export default function TermsOfService() {
	return (
		<div className="container mx-auto px-4 py-16 max-w-4xl">
			<h1 className="text-4xl font-bold mb-8">Kontinue AI Terms of Service</h1>
			<div className="space-y-6 text-muted-foreground">
				<p className="text-sm">
					<strong>Last Updated:</strong> June 10, 2026
				</p>
				<TermsUseAndBilling />
				<TermsProductAndBilling />
				<TermsLegalAndContact />
			</div>
		</div>
	);
}

function TermsUseAndBilling() {
	return (
		<section>
			<h2 className="text-2xl font-bold text-foreground mb-4">
				1. Introduction
			</h2>
			<p>
				Welcome to Kontinue AI! These Terms of Service ("Terms") govern your use
				of our website at https://kontinueai.com (the "Site") and all related
				services, software, and applications (collectively, the "Services")
				provided by Kontinue AI ("we," "our," "us").
			</p>
			<p className="mt-4">
				By using our Services, you agree to be bound by these Terms. If you do
				not agree to these Terms, please do not use our Services.
			</p>
			<p className="mt-4">
				<strong>You must be at least 13 years old to use our Services.</strong>{" "}
				If you are under 18, you must have your parent or guardian's permission
				to use the Services.
			</p>
		</section>
	);
}

function TermsProductAndBilling() {
	return (
		<>
			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">
					2. Description of Services
				</h2>
				<p>Kontinue AI provides a platform that allows you to:</p>
				<ul className="list-disc pl-6 space-y-2 mt-2">
					<li>
						Import conversations from supported AI chat platforms using
						available shared-link or export-file methods
					</li>
					<li>Organize and manage your AI conversations in one place</li>
					<li>Switch between different AI models for different tasks</li>
					<li>
						Choose another model for the next response in the same conversation
					</li>
					<li>Access multiple AI models through a single subscription</li>
					<li>
						Optionally connect third-party accounts (such as Google/Gmail,
						Google Calendar, Google Drive, GitHub, Notion, Vercel, and Todoist)
						so the assistant can read and act on them at your request — for
						example, reading your email, managing calendar events, or sending an
						email you compose
					</li>
				</ul>
			</section>

			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">
					3. Account Registration
				</h2>
				<p>
					To use certain features of our Services, you must create an account.
					You agree to:
				</p>
				<ul className="list-disc pl-6 space-y-2 mt-2">
					<li>Provide accurate, current, and complete information</li>
					<li>Maintain and update your information to keep it accurate</li>
					<li>Keep your password secure and confidential</li>
					<li>Notify us immediately of any unauthorized use of your account</li>
					<li>
						Be responsible for all activities that occur under your account
					</li>
				</ul>
			</section>

			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">
					4. User Content and Conduct
				</h2>
				<h3 className="text-xl font-semibold text-foreground mb-2">
					Your Content:
				</h3>
				<p>
					You retain ownership of all content you upload, import, or create
					through our Services ("User Content"). By using our Services, you
					grant us a license to store, process, and display your User Content
					solely to provide our Services to you.
				</p>

				<h3 className="text-xl font-semibold text-foreground mb-2 mt-4">
					Prohibited Conduct:
				</h3>
				<p className="mb-2">You agree not to:</p>
				<ul className="list-disc pl-6 space-y-2">
					<li>
						Use the Services for any illegal purpose or in violation of any laws
					</li>
					<li>
						Upload or share content that is harmful, threatening, abusive,
						harassing, defamatory, or otherwise objectionable
					</li>
					<li>
						Impersonate any person or entity or misrepresent your affiliation
					</li>
					<li>Interfere with or disrupt the Services or servers</li>
					<li>
						Attempt to gain unauthorized access to any part of the Services
					</li>
					<li>
						Use the Services to distribute malware, viruses, or harmful code
					</li>
					<li>
						Scrape, data mine, or use automated tools to access the Services
						without permission
					</li>
					<li>Resell or redistribute the Services without authorization</li>
				</ul>
			</section>

			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">
					5. Subscription Plans and Payments
				</h2>
				<h3 className="text-xl font-semibold text-foreground mb-2">
					Free Plan:
				</h3>
				<p>
					Our Free plan provides limited access to our Services with usage
					restrictions.
				</p>

				<h3 className="text-xl font-semibold text-foreground mb-2 mt-4">
					Paid Plans:
				</h3>
				<p>
					Our current paid plans are Starter ($5.99/month), Plus ($19.99/month),
					Pro ($59.99/month), and Max ($149.99/month). They provide different
					features and usage limits. By subscribing to a paid plan:
				</p>
				<ul className="list-disc pl-6 space-y-2 mt-2">
					<li>
						You authorize us to charge your payment method on a recurring
						monthly basis
					</li>
					<li>Your subscription will automatically renew unless you cancel</li>
					<li>You can cancel at any time through your account settings</li>
					<li>
						Cancellations take effect at the end of the current billing period
					</li>
					<li>
						We do not provide refunds for partial months or unused services
					</li>
				</ul>
			</section>

			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">
					6. Third-Party AI Services
				</h2>
				<p>
					Our Services integrate with third-party AI providers (OpenAI,
					Anthropic, Google, etc.). When you use these AI models through our
					platform:
				</p>
				<ul className="list-disc pl-6 space-y-2 mt-2">
					<li>
						Your prompts and conversations are sent to the respective AI
						provider
					</li>
					<li>
						Each provider has their own terms of service and privacy policy
					</li>
					<li>
						We are not responsible for the actions, content, or policies of
						these third-party providers
					</li>
					<li>
						The availability and performance of AI models depends on these
						third-party services
					</li>
				</ul>

				<h3 className="text-xl font-semibold text-foreground mb-2 mt-4">
					Connected Accounts:
				</h3>
				<p>
					If you connect a third-party account (such as Google/Gmail, Google
					Calendar, Google Drive, GitHub, Notion, Vercel, or Todoist), you
					authorize Kontinue AI to access and, where applicable, act on that
					account on your behalf to perform the actions you request. You can
					revoke this access at any time by disconnecting the connector in
					Settings → Connectors. Kontinue AI&apos;s access to and use of Google
					user data adheres to the{" "}
					<a
						href="https://developers.google.com/terms/api-services-user-data-policy"
						className="text-violet-600 hover:underline"
						target="_blank"
						rel="noreferrer"
					>
						Google API Services User Data Policy
					</a>
					, including the Limited Use requirements, as described in our Privacy
					Policy.
				</p>
			</section>
		</>
	);
}

function TermsLegalAndContact() {
	return (
		<>
			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">
					7. Intellectual Property
				</h2>
				<p>
					The Services, including all software, designs, text, graphics, logos,
					and other content (excluding User Content), are owned by Kontinue AI
					and protected by copyright, trademark, and other intellectual property
					laws. You may not copy, modify, distribute, or create derivative works
					without our permission.
				</p>
			</section>

			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">8. Privacy</h2>
				<p>
					Your use of the Services is also governed by our Privacy Policy.
					Please review our Privacy Policy to understand how we collect, use,
					and share your information.
				</p>
			</section>

			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">
					9. Termination
				</h2>
				<p>
					We may suspend or terminate your access to the Services at any time,
					with or without cause, with or without notice. You may terminate your
					account at any time by contacting us or through your account settings.
				</p>
				<p className="mt-4">
					Upon termination, you should export any User Content you wish to
					retain, as we may delete your data after account closure.
				</p>
			</section>

			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">
					10. Disclaimers
				</h2>
				<p className="uppercase font-semibold">
					THE SERVICES ARE PROVIDED "AS IS" AND "AS AVAILABLE" WITHOUT
					WARRANTIES OF ANY KIND, EITHER EXPRESS OR IMPLIED, INCLUDING BUT NOT
					LIMITED TO WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR
					PURPOSE, OR NON-INFRINGEMENT.
				</p>
				<p className="mt-4">
					We do not guarantee that the Services will be uninterrupted,
					error-free, or secure. We do not warrant the accuracy, completeness,
					or reliability of any content or AI-generated responses.
				</p>
			</section>

			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">
					11. Limitation of Liability
				</h2>
				<p className="uppercase font-semibold">
					TO THE MAXIMUM EXTENT PERMITTED BY LAW, KONTINUE AI SHALL NOT BE
					LIABLE FOR ANY INDIRECT, INCIDENTAL, SPECIAL, CONSEQUENTIAL, OR
					PUNITIVE DAMAGES, OR ANY LOSS OF PROFITS OR REVENUES, WHETHER INCURRED
					DIRECTLY OR INDIRECTLY, OR ANY LOSS OF DATA, USE, GOODWILL, OR OTHER
					INTANGIBLE LOSSES.
				</p>
				<p className="mt-4 uppercase font-semibold">
					IN NO EVENT SHALL OUR TOTAL LIABILITY EXCEED THE AMOUNT YOU PAID US IN
					THE PAST TWELVE MONTHS, OR $100, WHICHEVER IS GREATER.
				</p>
			</section>

			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">
					12. Indemnification
				</h2>
				<p>
					You agree to indemnify and hold harmless Kontinue AI from any claims,
					damages, losses, liabilities, and expenses (including legal fees)
					arising from your use of the Services, your User Content, or your
					violation of these Terms.
				</p>
			</section>

			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">
					13. Changes to Terms
				</h2>
				<p>
					We may modify these Terms at any time. We will notify you of material
					changes by posting the updated Terms on our Site. Your continued use
					of the Services after changes constitutes acceptance of the modified
					Terms.
				</p>
			</section>

			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">
					14. Governing Law and Disputes
				</h2>
				<p>
					These Terms are governed by the laws of the State of California,
					without regard to conflict of law principles. Any disputes shall be
					resolved through binding arbitration in accordance with the rules of
					the American Arbitration Association, except for small claims court
					matters.
				</p>
				<p className="mt-4 uppercase font-semibold">
					YOU AGREE TO RESOLVE DISPUTES ON AN INDIVIDUAL BASIS AND WAIVE ANY
					RIGHT TO PARTICIPATE IN CLASS ACTION LAWSUITS OR CLASS-WIDE
					ARBITRATION.
				</p>
			</section>

			<section>
				<h2 className="text-2xl font-bold text-foreground mb-4">
					15. Contact Us
				</h2>
				<p>If you have questions about these Terms, please contact us at:</p>
				<p className="mt-4">
					<strong>Kontinue AI</strong>
					<br />
					Email:{" "}
					<a
						href="mailto:legal@kontinueai.com"
						className="text-violet-600 hover:underline"
					>
						legal@kontinueai.com
					</a>
				</p>
			</section>
		</>
	);
}
