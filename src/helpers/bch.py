from typing import List, Optional, Sequence, Tuple

class BCH:
    """A systematic binary cyclic code of short length: data_bits bits of
    data followed by the remainder of their division by generator.

    XORing mask into every codeword is part of the code, as QR Code does with
    its format information. Decoding compares against every codeword, so it
    is meant for codes with few data bits.
    """

    def __init__(self, generator: int, data_bits: int, mask: int = 0) -> None:
        if generator < 1 or not 0 < data_bits <= 16:
            raise ValueError("invalid code parameters")
        self.generator: int = generator
        self.data_bits: int = data_bits
        self.check_bits: int = generator.bit_length() - 1
        self.mask: int = mask

    @property
    def length(self) -> int:
        return self.data_bits + self.check_bits

    def encode(self, data: int) -> int:
        if not 0 <= data < 1 << self.data_bits:
            raise ValueError("data does not fit in the code")
        remainder = data << self.check_bits
        for shift in range(self.data_bits - 1, -1, -1):
            if remainder >> (shift + self.check_bits) & 1:
                remainder ^= self.generator << shift
        return (data << self.check_bits | remainder) ^ self.mask

    def codewords(self) -> List[int]:
        return [self.encode(data) for data in range(1 << self.data_bits)]

    @property
    def distance(self) -> int:
        """The smallest number of bits in which two codewords differ."""
        words = [word ^ self.mask for word in self.codewords()]
        return min(bin(word).count("1") for word in words[1:])

    def decode(self, copies: Sequence[Tuple[int, int]]) -> Optional[int]:
        """The data of a codeword received as one or more copies.

        Each copy is (word, erased), where the set bits of erased mark the
        bits of word that were not received. Returns None unless
        2 * errors + erasures, over all copies, is below the distance of the
        repeated code, which makes the answer unique.
        """
        erasures = sum(bin(erased).count("1") for _, erased in copies)
        limit = self.distance * len(copies)
        for data, codeword in enumerate(self.codewords()):
            errors = sum(bin((word ^ codeword) & ~erased).count("1") for word, erased in copies)
            if 2 * errors + erasures < limit:
                return data
        return None
