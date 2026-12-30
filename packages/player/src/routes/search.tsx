import { search } from "@actupny/affinites-editor";
import { createFileRoute } from "@tanstack/react-router";
import { ActionButton, Text } from "@react-spectrum/s2/ActionButton";
import { Form } from "@react-spectrum/s2/Form";
import Search from "@react-spectrum/s2/icons/Search";

export const Route = createFileRoute("/search")({
    component: SearchPage,
});

function SearchPage () {
    async function handleSearch () {
        "use server";

        const res = await search("affinity group");
        console.log(res);
    }

    return (
        <main>
            <Form action={ handleSearch }>
                <ActionButton type="submit">
                    <Search />
                    <Text>Search</Text>
                </ActionButton>
            </Form>
        </main>
    );
}
