#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12,<3.14"
# dependencies = [
#   "click",
#   "pyyaml",
# ]
# ///

"""Seed the GraphQL API with interview data."""

import click
import os
from pathlib import Path
import yaml
from difflib import SequenceMatcher
from dataclasses import dataclass
import datetime as dt
import json
import urllib.request


SEED_QUERY = """
mutation SeedInterview($input: SeedInterviewInput!) {
    seedInterview(input: $input) {
        statementCount
        transcriptUid
        embeddingsQueued
        interview {
            date
            narrator {
                name
                uid
            }
            number
            uid
        }
    }
}
"""


@dataclass
class Interview:
    interview_number: int
    narrator: str
    interviewer: str
    interview_date: dt.date
    copyright_year: str
    filename: str


@dataclass
class VimeoVideo:
    id: str
    name: str
    stem: str
    ext: str


def match_interview(interview_fname: str, interview_data) -> Interview | None:
    interviews = interview_data.get("interviews", [])
    sm = SequenceMatcher()
    sm.set_seq2(interview_fname)
    ratios = [
        (interview, sm.set_seq1(interview.get("filename")) or sm.ratio())
        for interview in interviews
    ]
    ratios = sorted(ratios, key=lambda x: x[1], reverse=True)
    most_similar_interview = ratios[0]
    if most_similar_interview and most_similar_interview[1] >= 0.5:
        return Interview(
            interview_number=most_similar_interview[0].get("interview_number"),
            narrator=most_similar_interview[0].get("narrator"),
            interviewer=most_similar_interview[0].get("interviewer"),
            interview_date=most_similar_interview[0].get("interview_date"),
            copyright_year=most_similar_interview[0].get("copyright_year"),
            filename=most_similar_interview[0].get("filename"),
        )
    return None


def match_vimeo_video(interview: Interview, vimeo_data) -> VimeoVideo | None:
    videos = vimeo_data.get("videos", [])
    sm = SequenceMatcher()
    sm.set_seq2(f"{interview.interview_number} {interview.narrator}")
    ratios = [(video, sm.set_seq1(video.get("name")) or sm.ratio()) for video in videos]
    ratios = sorted(ratios, key=lambda x: x[1], reverse=True)
    most_similar_video = ratios[0] if ratios else None
    if most_similar_video and most_similar_video[1] >= 0.5:
        return VimeoVideo(
            id=most_similar_video[0].get("id"),
            name=most_similar_video[0].get("name"),
            stem=most_similar_video[0].get("stem"),
            ext=most_similar_video[0].get("ext"),
        )
    return None


def get_seed_query(
    interview: Interview,
    vimeo_video: VimeoVideo | None,
    transcription_segments,
    overwrite: bool = False,
):
    input_data = {
        "input": {
            "number": interview.interview_number,
            "narrator": interview.narrator,
            "date": interview.interview_date.isoformat(),
            "segments": json.dumps(transcription_segments),
            "overwrite": overwrite,
        },
    }

    if vimeo_video:
        input_data["input"]["assets"] = {"vimeoId": vimeo_video.id}

    request_data = {
        "query": SEED_QUERY,
        "variables": input_data,
    }
    return request_data


def execute_seed_query(request_data, graphql_endpoint: str):
    req = urllib.request.Request(
        graphql_endpoint,
        data=json.dumps(request_data).encode("utf-8"),
        headers={"Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req) as response:
        return json.load(response)


@click.command()
@click.argument("transcript", type=Path)
@click.option(
    "--vimeo-manifest",
    type=Path,
    help="Path to the Vimeo manifest file",
    default="docs/vimeo-manifest.yaml",
)
@click.option(
    "--graphql-endpoint",
    type=str,
    help="GraphQL endpoint URL",
    default=lambda: os.environ.get("GRAPHQL_ENDPOINT", "http://localhost:6060/graphql"),
)
@click.option(
    "--interview-manifest",
    type=Path,
    help="Path to the interview manifest file",
    default="docs/interview-manifest.yaml",
)
@click.option(
    "--overwrite",
    is_flag=True,
    help="Overwrite existing interviews in the database",
)
def main(
    vimeo_manifest: Path,
    graphql_endpoint: str,
    interview_manifest: Path,
    transcript: Path,
    overwrite: bool,
):
    with open(interview_manifest, "r") as f:
        interview_data = yaml.safe_load(f)
    if not interview_data:
        print(f"Failed to load interview data from: {interview_manifest}")
        return
    with open(vimeo_manifest, "r") as f:
        vimeo_data = yaml.safe_load(f)
    if not vimeo_data:
        print(f"Failed to load Vimeo data from: {vimeo_manifest}")
        return

    if transcript is None or not transcript.exists():
        print(f"not found: {transcript}")
        return

    if transcript.is_file():
        transcripts = [transcript]

    if transcript.is_dir():
        transcripts = [transcript_file for transcript_file in transcript.glob("*.json")]

    for transcript in transcripts:
        name = transcript.name
        print(f"Seeding interview from transcript: {name}")

        interview = match_interview(transcript.stem, interview_data)
        if not interview:
            print(f"Interview {name} not found in the interview manifest.")
            continue

        vimeo_video = match_vimeo_video(interview, vimeo_data)
        if not vimeo_video:
            print(f"No matching Vimeo video found for interview {name}.")

        with open(transcript, "r") as f:
            transcript_data = json.load(f)
        transcription = transcript_data.get("transcription")

        seed_query = get_seed_query(
            interview,
            vimeo_video,
            transcription.get("segments", []),
            overwrite=overwrite,
        )
        # print(f"Seed query: {json.dumps(seed_query)}")
        res = execute_seed_query(seed_query, graphql_endpoint)
        print(f"Seed query response: {json.dumps(res, indent=4)}")


if __name__ == "__main__":
    main()
