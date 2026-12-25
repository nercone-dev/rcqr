from typing import List, Sequence, Tuple

Point = Tuple[float, float]

class Homography:
    """A projective map of the plane, held as a 3x3 matrix in row order."""

    def __init__(self, matrix: Sequence[float]) -> None:
        if len(matrix) != 9:
            raise ValueError("a homography has 9 coefficients")
        self.matrix: Tuple[float, ...] = tuple(matrix)

    @classmethod
    def from_points(cls, source: Sequence[Point], target: Sequence[Point]) -> "Homography":
        """The map that takes four source points to four target points.

        Raises ValueError if three of the points of either side are on a line.
        """
        if len(source) != 4 or len(target) != 4:
            raise ValueError("a homography is defined by four points")
        rows: List[List[float]] = []
        for (x, y), (u, v) in zip(source, target):
            rows.append([x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u])
            rows.append([0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v])
        return cls(cls.solve(rows) + [1.0])

    @staticmethod
    def solve(rows: List[List[float]]) -> List[float]:
        """Solves a square linear system, given as rows that end in the constant."""
        size = len(rows)
        rows = [list(row) for row in rows]
        for column in range(size):
            pivot = column
            for row in range(column + 1, size):
                if abs(rows[row][column]) > abs(rows[pivot][column]):
                    pivot = row
            if abs(rows[pivot][column]) < 1e-9:
                raise ValueError("the points do not define a homography")
            rows[column], rows[pivot] = rows[pivot], rows[column]
            for row in range(size):
                if row != column:
                    factor = rows[row][column] / rows[column][column]
                    for i in range(column, size + 1):
                        rows[row][i] -= factor * rows[column][i]
        return [rows[i][size] / rows[i][i] for i in range(size)]

    def apply(self, x: float, y: float) -> Point:
        """Maps a point; raises ValueError for one that maps to infinity."""
        m = self.matrix
        w = m[6] * x + m[7] * y + m[8]
        if abs(w) < 1e-12:
            raise ValueError("the point maps to infinity")
        return (m[0] * x + m[1] * y + m[2]) / w, (m[3] * x + m[4] * y + m[5]) / w
