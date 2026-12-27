import "#/styles/routes/home.sss";
import styles from "#/styles/routes/modules.module.sss";

import { createFileRoute } from "@tanstack/react-router";
import { Card, CardPreview, Image, Content, Text, Footer } from "@react-spectrum/s2/Card";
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
                <CardPreview>
                    <Image src="" />
                </CardPreview>
                <Content>
                    <Text slot="title">Card title</Text>
                    <ActionMenu>
                        <MenuItem>Edit</MenuItem>
                        <MenuItem>Share</MenuItem>
                        <MenuItem>Delete</MenuItem>
                    </ActionMenu>
                    <Text slot="description">Card description. Give a concise overview of the context or functionality that's mentioned in the card title.</Text>
                </Content>
                <Footer>
                    <StatusLight size="S" variant="positive">Published</StatusLight>
                </Footer>
            </Card>

        </main>
    );
}
