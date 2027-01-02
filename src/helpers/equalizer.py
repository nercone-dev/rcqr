from __future__ import annotations

from typing import List, Optional, Sequence

class Equalizer:
    """A weighted sum of inputs that comes as near as possible to what is
    known for some cases.

    Where several sources are mixed in each input, as in a blurred image, it
    takes them apart as far as the noise in the inputs allows, whatever
    mixed them.
    """

    __slots__ = ("weights",)

    def __init__(self, weights: Sequence[float]) -> None:
        self.weights: List[float] = list(weights)

    def apply(self, inputs: Sequence[float]) -> float:
        """The sum for these inputs, of which there has to be one for each weight."""
        return sum([weight * value for weight, value in zip(self.weights, inputs)])

class EqualizerCases:
    """The cases from which an Equalizer is made, added up."""

    __slots__ = ("inputs", "squares", "results")

    def __init__(self, inputs: int) -> None:
        self.inputs: int = inputs
        # For each input, its products with itself and the inputs after it, and that with the result.
        self.squares: List[List[float]] = [[0.0] * (inputs - i) for i in range(inputs)]
        self.results: List[float] = [0.0] * inputs

    def copy(self) -> EqualizerCases:
        out = EqualizerCases(self.inputs)
        out.squares = list(self.squares)
        out.results = list(self.results)
        return out

    def add(self, inputs: Sequence[float], result: float, weight: float = 1.0) -> None:
        """Adds a case in which these inputs should give this result, and which counts weight times."""
        if len(inputs) != self.inputs:
            raise ValueError("there is not one value for each input")
        for i, value in enumerate(inputs):
            scale = value * weight
            self.squares[i] = [total + scale * other for total, other in zip(self.squares[i], inputs[i:])]
            self.results[i] += scale * result

    def solve(self, ridge: float) -> Optional[Equalizer]:
        """The weights with the least squared error, where their own squares
        count as ridge such errors. A larger ridge keeps them small if there
        are few cases. None if the cases do not tell them, which a ridge
        above 0 excludes."""
        count = self.inputs
        # Each row from the diagonal on, and the result. The matrix is symmetric and positive, so no
        # rows have to change places, and what is before the diagonal is known without it.
        rows = [[*row, result] for row, result in zip(self.squares, self.results)]
        for i, row in enumerate(rows):
            row[0] += ridge
        for column in range(count):
            pivot_row = rows[column]
            pivot = pivot_row[0]
            if not pivot > 1e-12:
                return None
            for i in range(column + 1, count):
                factor = pivot_row[i - column] / pivot
                rows[i] = [value - factor * other for value, other in zip(rows[i], pivot_row[i - column:])]
        weights = [0.0] * count
        for i in range(count - 1, -1, -1):
            row = rows[i]
            weights[i] = (row[-1] - sum([value * weight for value, weight in zip(row[1:-1], weights[i + 1:])])) / row[0]
        return Equalizer(weights)
