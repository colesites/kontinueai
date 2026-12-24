// How long the turn behind a saved reply took, for its "Worked for" line.

import { createContext } from "react";

export const TurnTimeContext = createContext<number | null>(null);
