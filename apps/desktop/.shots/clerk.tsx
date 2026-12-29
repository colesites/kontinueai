import React from "react";
const user = { id: "u1", firstName: "Ada", lastName: "Mensah", fullName: "Ada Mensah", username: "ada", imageUrl: "", hasImage: false, primaryEmailAddress: { emailAddress: "ada@example.com" }, emailAddresses: [], publicMetadata: {}, reload: async () => {} };
const auth = { isLoaded: true, isSignedIn: true, userId: "u1", sessionId: "s1", getToken: async () => "t", has: ({ plan }: any) => String(plan).includes("pro"), signOut: async () => {}, orgId: null, orgRole: null, sessionClaims: {} };
export const ClerkProvider = ({ children }: any) => <>{children}</>;
export const useAuth = () => auth as any;
export const useUser = () => ({ isLoaded: true, isSignedIn: true, user }) as any;
export const useClerk = () => ({ signOut: async () => {}, openUserProfile() {}, session: null, user }) as any;
export const useSignIn = () => ({ isLoaded: true, signIn: {}, setActive() {} }) as any;
export const useSession = () => ({ isLoaded: true, session: null }) as any;
export class Clerk {}
