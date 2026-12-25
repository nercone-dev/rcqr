from typing import ClassVar, Dict, List, Optional, Sequence, Tuple

class ReedSolomon:
    """Reed-Solomon codes over GF(256), correcting errors and erasures.

    The field is defined by its primitive polynomial, in which 2 must be a
    generator. The roots of a code with k check symbols are 2^first_root,
    ..., 2^(first_root + k - 1). Symbols are given with the highest power
    first, so the check symbols are at the end.
    """

    ORDER: ClassVar[int] = 255

    def __init__(self, polynomial: int = 0x11D, first_root: int = 0) -> None:
        self.polynomial: int = polynomial
        self.first_root: int = first_root
        self.exp: List[int] = []
        self.log: List[int] = [0] * 256
        value = 1
        for i in range(self.ORDER):
            if not 0 < value < 256 or (i > 0 and value == 1):
                raise ValueError("polynomial must be primitive of degree 8")
            self.exp.append(value)
            self.log[value] = i
            value <<= 1
            if value & 0x100:
                value ^= polynomial
        if value != 1:
            raise ValueError("polynomial must be primitive of degree 8")
        self.exp += self.exp
        self._generators: Dict[int, List[int]] = {}

    def multiply(self, a: int, b: int) -> int:
        if a == 0 or b == 0:
            return 0
        return self.exp[self.log[a] + self.log[b]]

    def divide(self, a: int, b: int) -> int:
        if b == 0:
            raise ZeroDivisionError("division by zero in GF(256)")
        if a == 0:
            return 0
        return self.exp[self.log[a] + self.ORDER - self.log[b]]

    def power(self, exponent: int) -> int:
        """2 to the power of exponent, which may be negative."""
        return self.exp[exponent % self.ORDER]

    def evaluate(self, polynomial: Sequence[int], x: int) -> int:
        """The value at x of a polynomial given with the highest power first."""
        if x == 0:
            return polynomial[-1] if polynomial else 0
        exp, log = self.exp, self.log
        factor = log[x]
        value = 0
        for coefficient in polynomial:
            value = exp[log[value] + factor] ^ coefficient if value else coefficient
        return value

    def product(self, a: Sequence[int], b: Sequence[int]) -> List[int]:
        out = [0] * (len(a) + len(b) - 1)
        for i, x in enumerate(a):
            for j, y in enumerate(b):
                out[i + j] ^= self.multiply(x, y)
        return out

    def generator(self, checks: int) -> List[int]:
        """The generator polynomial for checks check symbols, highest power first."""
        if checks not in self._generators:
            out = [1]
            for i in range(checks):
                out = self.product(out, [1, self.power(self.first_root + i)])
            # Used again for every block of a symbol.
            self._generators[checks] = out
        return list(self._generators[checks])

    def encode(self, data: Sequence[int], checks: int) -> bytes:
        """The check symbols for data."""
        if checks < 0 or len(data) + checks > self.ORDER:
            raise ValueError("Reed-Solomon block is too long")
        generator = self.generator(checks)
        remainder = [0] * checks
        for symbol in data:
            factor = symbol ^ (remainder[0] if checks else 0)
            remainder = remainder[1:] + [0] if checks else remainder
            for i in range(checks):
                remainder[i] ^= self.multiply(generator[i + 1], factor)
        return bytes(remainder)

    def syndromes(self, block: Sequence[int], checks: int) -> List[int]:
        return [self.evaluate(block, self.power(self.first_root + i)) for i in range(checks)]

    def decode(self, block: Sequence[int], checks: int, erasures: Sequence[int] = (), reserve: int = 0) -> Tuple[bytes, List[int]]:
        """Corrects block, whose last checks symbols are check symbols.

        erasures are the indexes of symbols known to be unreliable. Up to t
        errors at unknown places are corrected as long as
        2 * t + len(erasures) <= checks - reserve; the reserved check symbols
        only detect. Returns the corrected block and the indexes of the
        symbols that changed; raises ValueError if it cannot be corrected.
        """
        size = len(block)
        if not 0 <= checks <= size or size > self.ORDER:
            raise ValueError("Reed-Solomon block is too long")
        if len(set(erasures)) != len(erasures) or any(not 0 <= i < size for i in erasures):
            raise ValueError("invalid erasure position")
        syndromes = self.syndromes(block, checks)
        if not any(syndromes):
            return bytes(block), []
        budget = checks - reserve - len(erasures)
        if budget < 0:
            raise ValueError("too many errors")

        # From here on, polynomials have the lowest power first.
        locator = [1]
        for i in erasures:
            locator = self.product(locator, [1, self.power(size - 1 - i)])
        locator = self.berlekamp_massey(syndromes, locator, len(erasures))
        degree = len(locator) - 1
        if 2 * (degree - len(erasures)) > budget:
            raise ValueError("too many errors")

        evaluator = self.product(syndromes, locator)[:checks]
        derivative = [c if i % 2 == 0 else 0 for i, c in enumerate(locator[1:])]
        out = list(block)
        found = 0
        for i in range(size):
            position = size - 1 - i
            inverse = self.power(-position)
            if self.evaluate(locator[::-1], inverse) != 0:
                continue
            found += 1
            slope = self.evaluate(derivative[::-1], inverse)
            if slope == 0:
                raise ValueError("too many errors")
            value = self.divide(self.evaluate(evaluator[::-1], inverse), slope)
            out[i] ^= self.multiply(value, self.power(position * (1 - self.first_root)))
        if found != degree or any(self.syndromes(out, checks)):
            raise ValueError("too many errors")
        return bytes(out), [i for i in range(size) if out[i] != block[i]]

    def berlekamp_massey(self, syndromes: Sequence[int], locator: Optional[Sequence[int]] = None, erasures: int = 0) -> List[int]:
        """The shortest locator polynomial (lowest power first) that extends
        locator, the locator of erasures erasures, and generates syndromes."""
        current = list(locator) if locator is not None else [1]
        previous = list(current)
        length = erasures
        for n in range(erasures, len(syndromes)):
            discrepancy = 0
            for i, coefficient in enumerate(current[:n + 1]):
                discrepancy ^= self.multiply(coefficient, syndromes[n - i])
            previous = [0] + previous
            if discrepancy == 0:
                continue
            width = max(len(current), len(previous))
            updated = [0] * width
            for i, coefficient in enumerate(current):
                updated[i] = coefficient
            for i, coefficient in enumerate(previous):
                updated[i] ^= self.multiply(discrepancy, coefficient)
            if 2 * length <= n + erasures:
                length = n + 1 + erasures - length
                previous = [self.divide(c, discrepancy) for c in current]
            current = updated
        while len(current) > 1 and current[-1] == 0:
            current.pop()
        return current
