use std::ops::{Index, IndexMut};

/// A square table, indexed by `(row, column)`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Grid<T> {
    size: usize,
    cells: Vec<T>,
}

impl<T: Clone> Grid<T> {
    /// # Panics
    ///
    /// If so many cells cannot be counted.
    pub fn new(size: usize, value: T) -> Grid<T> {
        Grid { size, cells: vec![value; Self::count(size)] }
    }
}

impl<T> Grid<T> {
    fn count(size: usize) -> usize {
        size.checked_mul(size).expect("the grid is too large")
    }

    /// A table whose cell at `(row, column)` is `cell(row, column)`.
    ///
    /// # Panics
    ///
    /// If so many cells cannot be counted.
    pub fn from_fn(size: usize, mut cell: impl FnMut(usize, usize) -> T) -> Grid<T> {
        let mut cells = Vec::with_capacity(Self::count(size));
        for row in 0..size {
            for column in 0..size {
                cells.push(cell(row, column));
            }
        }
        Grid { size, cells }
    }

    /// The number of rows, which is also the number of columns.
    pub fn size(&self) -> usize {
        self.size
    }

    pub fn row(&self, row: usize) -> &[T] {
        &self.cells[row * self.size..(row + 1) * self.size]
    }

    /// Every cell, row by row.
    pub fn cells(&self) -> &[T] {
        &self.cells
    }
}

impl<T> Index<(usize, usize)> for Grid<T> {
    type Output = T;

    fn index(&self, (row, column): (usize, usize)) -> &T {
        assert!(column < self.size, "column is outside the grid");
        &self.cells[row * self.size + column]
    }
}

impl<T> IndexMut<(usize, usize)> for Grid<T> {
    fn index_mut(&mut self, (row, column): (usize, usize)) -> &mut T {
        assert!(column < self.size, "column is outside the grid");
        &mut self.cells[row * self.size + column]
    }
}
