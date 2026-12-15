#!/usr/bin/env python3
# Header readability: the PR identity sits in the title, immediately after the
# `tuicr` brand on the left, instead of being stranded in the right cluster far
# from the title. The update badge stays right-aligned.
import re

from e2e import Scenario, scenario


@scenario
def main(s: Scenario) -> None:
    review = s.pr_open()
    review.wait_for("More description text here")
    header = review.screen().splitlines()[0]
    assert re.match(r"\s*tuicr\s*·\s*PR Mode · octo/demo#1", header), (
        f"PR identity is not in the left title next to the brand: {header!r}"
    )
    print("HEADER TITLE\n" + header)
    review.quit()
