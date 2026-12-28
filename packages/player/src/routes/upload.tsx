import { createFileRoute } from "@tanstack/react-router";
import { Form } from "@react-spectrum/s2/Form";
import { Button } from "@react-spectrum/s2/Button";
import { IllustratedMessage, Heading, Content } from "@react-spectrum/s2/IllustratedMessage";
import FolderOpen from "@react-spectrum/s2/illustrations/linear/FolderOpen";
import { useCallback, useActionState, useRef } from "react";
import { useDropzone } from "react-dropzone";
import { ButtonGroup } from "@react-spectrum/s2";
import styles from "#/styles/routes/upload.module.scss";

export const Route = createFileRoute("/upload")({
    component: UploadPage,
});

const {
    VITE_AUOHP_API_URI: API_URI = "http://localhost:3030",
} = import.meta.env;

function UploadPage () {
    const fileInputRef = useRef<HTMLInputElement | null>(null);
    const { getRootProps, getInputProps, isDragActive, acceptedFiles, clearFiles } = useDropzone({
        maxFiles: 1,
        accept: { "application/msword": [] },
        onDrop: (files: File[]) => {
            if (fileInputRef.current) {
                const dataTransfer = new DataTransfer();
                dataTransfer.items.add(files[0]);
                fileInputRef.current.files = dataTransfer.files;
            }
        },
    });

    async function handleUpload (data: FormData) {
        "use server";

        data.append("metadata", JSON.stringify({ is: Math.random() >= 0.5, has: Math.random() <= 0.5, meta: "data" }));

        const response = await fetch(`${ API_URI }/rpc/upload-transcription`, {
            method: "POST",
            body: data,
        });
        if (!response.ok) {
            throw new Error(`Upload failed with status ${ response.status }`);
        }

        clearFiles();
    }

    return (
        <main>
            <Form action={ handleUpload }>
                <div className={ styles.formWrapper }>
                    <div { ...getRootProps() }>
                        <input { ...getInputProps() } />
                        <IllustratedMessage>
                            <FolderOpen />
                            <Heading>{ isDragActive ? "Drop to upload" : "Drag files here." }</Heading>
                            <Content>{ acceptedFiles.length === 0 ? "No files selected." : acceptedFiles[0].name }</Content>
                        </IllustratedMessage>
                    </div>
                    <ButtonGroup isDisabled={ acceptedFiles.length !== 1 }>
                        <Button variant="secondary" type="button" onPress={ () => clearFiles() }>Clear</Button>
                        <Button variant="accent" type="submit">Upload</Button>
                    </ButtonGroup>
                    <input type="file" name="file" style={{ visibility: "hidden" }} ref={ fileInputRef } />
                </div>
            </Form>
        </main>
    );
}
