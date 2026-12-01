import ReactDOM from "react-dom/client";
import { useContext } from "react";
import "shared/index.css";
import { createRouter, RouterProvider } from "@tanstack/react-router";
import { MutationCache, QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { toast } from "sonner";
import { GeneralErrorComponent, ThemeContextProvider } from "@eunomia/ui";
import { routeTree } from "./routeTree.gen";
import { AuthContextProvider } from "shared/src/context/AuthContext.tsx";
import {
  GlobalInfoContextProvider,
  GlobalInfoContext,
} from "shared/src/context/GlobalInfoContext.tsx";
import { SSIAuthContextProvider } from "shared/src/context/SSIAuthContext.tsx";

/**
 * Global QueryClient instance. A failed action is toasted unless its mutation reports it itself.
 */
export const queryClient = new QueryClient({
  mutationCache: new MutationCache({
    onError: (error, _variables, _context, mutation) => {
      if (!mutation.options.onError) toast.error(error.message);
    },
  }),
});

// Create a new router instance
const router = createRouter({
  routeTree,
  context: { queryClient, api_gateway: "" },
  basepath: "/admin",
  defaultPreload: "intent",
  defaultErrorComponent: GeneralErrorComponent,
});

const App = () => {
  const globalInfo = useContext(GlobalInfoContext);
  return <RouterProvider router={router} context={{ api_gateway: globalInfo!.api_gateway }} />;
};

ReactDOM.createRoot(document.getElementById("root")!).render(
  <ThemeContextProvider>
    <GlobalInfoContextProvider>
      <QueryClientProvider client={queryClient}>
        <AuthContextProvider>
          <SSIAuthContextProvider>
            <App />
          </SSIAuthContextProvider>
        </AuthContextProvider>
      </QueryClientProvider>
    </GlobalInfoContextProvider>
  </ThemeContextProvider>,
);
