import React from "react";
import { getFunctionName } from "convex/server";
import { queries } from "./data";
export class ConvexReactClient { query = async (r: any) => queries(getFunctionName(r), {}); mutation = async () => null; action = async () => null; setAuth() {} clearAuth() {} connectionState() { return { isWebSocketConnected: true }; } }
const client = new ConvexReactClient();
export const ConvexProviderWithAuth = ({ children }: any) => <>{children}</>;
export const ConvexProvider = ConvexProviderWithAuth;
export const useConvex = () => client as any;
export const useConvexAuth = () => ({ isAuthenticated: true, isLoading: false });
const conn = { isWebSocketConnected: true, hasInflightRequests: false, hasEverConnected: true };
export const useConvexConnectionState = () => conn as any;
export const useQuery = (r: any, args?: any) => (args === "skip" ? undefined : queries(getFunctionName(r), args ?? {}));
const pages = { results: [], status: "Exhausted", loadMore() {}, isLoading: false };
export const usePaginatedQuery = () => pages as any;
const fn = async () => "u1";
export const useMutation = () => Object.assign(fn, { withOptimisticUpdate: () => fn }) as any;
export const useAction = () => fn as any;
