import "#/styles/routes/home.sss";
import styles from "#/styles/routes/modules.module.sss";
import { greet } from "@actupny/affinites-editor";

import { createFileRoute } from "@tanstack/react-router";
import { Card, Content, Text, Footer } from "@react-spectrum/s2/Card";
import { ActionMenu, MenuItem } from "@react-spectrum/s2/ActionMenu";
import { StatusLight } from "@react-spectrum/s2/StatusLight";
import { style } from "@react-spectrum/s2/style" with { type: "macro" };

export const Route = createFileRoute("/")({ component: MainPage });

function MainPage () {
    return (
        <main>
            <h1>Welcome to TanStack Start</h1>
            <div id="home-div" className={ style({ backgroundColor: "red-400", color: "white" }) }>
                <p className={ styles.monopar }>
                    Edit <code>src/routes/index.tsx</code> to get started.
                </p>
            </div>

            <Card>
                <Content>
                    <Text slot="title">5 Reasons Drinking Milk on the Toilet Is Kind Of A Game Changer</Text>
                    <ActionMenu>
                        <MenuItem onPress={ () => greet("her") }>Ann</MenuItem>
                    </ActionMenu>
                    <Text slot="description">
                        I spend so much time making sweet love on my wife that
                        it's hard to hear anything over the clatter of her breasts.
                    </Text>
                </Content>
                <Footer>
                    <StatusLight size="S" variant="positive">Published</StatusLight>
                </Footer>
            </Card>

        </main>
    );
}
