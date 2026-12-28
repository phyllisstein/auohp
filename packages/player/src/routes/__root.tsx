import "@react-spectrum/s2/page.css";
import "#/styles/body.scss";

import {
    HeadContent,
    Scripts,
    createRootRoute,
    useRouter,
    Outlet,
    type NavigateOptions,
    type ToOptions,
} from "@tanstack/react-router";
import { TanStackRouterDevtoolsPanel } from "@tanstack/react-router-devtools";
import { TanStackDevtools } from "@tanstack/react-devtools";
import { ReactQueryDevtoolsPanel } from "@tanstack/react-query-devtools";
import { RouteNavigationPanel } from "#/devtools/index.ts";
import { ErrorBoundary } from "@suspensive/react";
import { Provider } from "@react-spectrum/s2/Provider";

// Configure the type of the `href` and `routerOptions` props on all React Spectrum components.
declare module "@react-spectrum/s2/Provider" {
    interface RouterConfig {
        href: ToOptions;
        routerOptions: Omit<NavigateOptions, keyof ToOptions>;
    }
}

export const Route = createRootRoute({
    component: () => {
        return (
            <ErrorBoundary
                fallback={
                    ({ error, reset }) => {
                        console.error("Error occurred: %o", error);
                        return (
                            <div>
                                <div>Error: { error.message }</div>
                                <button onClick={ reset }>Retry</button>
                            </div>
                        );
                    }
                }>
                <Outlet />
            </ErrorBoundary>
        );
    },
    shellComponent: RootDocument,
    notFoundComponent: () => <div>Not found</div>,
    head: () => ({
        meta: [
            { charSet: "utf-8" },
            { content: "width=device-width, initial-scale=1", name: "viewport" },
        ],
    }),
});

function RootDocument ({ children }: { children: React.ReactNode }) {
    const router = useRouter();
    return (
        <html lang="en">
            <head>
                <HeadContent />
            </head>
            <body>
                <TanStackDevtools
                    config={{
                        position: "bottom-right",
                    }}
                    plugins={ [
                        {
                            name: "Router",
                            render: <TanStackRouterDevtoolsPanel />,
                        },
                        {
                            name: "Query",
                            render: <ReactQueryDevtoolsPanel />,
                        },
                        {
                            name: "Navigation",
                            render: <RouteNavigationPanel />,
                        },
                    ] } />
                <Provider
                    background="layer-1"
                    router={{
                        navigate: (href, opts) => {
                            if (typeof href === "string") return;
                            console.log("Navigating with href:", href, "and opts:", opts);
                            return router.navigate({ ...href, ...opts });
                        },
                        useHref: href => {
                            if (typeof href === "string") return href;
                            return router.buildLocation(href).href;
                        },
                    }}>
                    { children }
                </Provider>
                <Scripts />
            </body>
        </html>
    );
}
