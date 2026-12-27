import { createFileRoute } from "@tanstack/react-router";

export const Route = createFileRoute("/upload")({
    component: UploadPage,
});

function UploadPage () {
    return <div>Hello "/upload"!</div>;
}
