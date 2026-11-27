namespace acme.bookshop;

using { managed, cuid } from '@sap/cds/common';
using acme.common.Currencies from './common';

@title: 'Books'
entity Books : managed, cuid {
  title  : String(111) @mandatory;
  stock  : Integer;
  price  : Decimal(9,2);
  author : Association to Authors;
  items  : Composition of many OrderItems on items.book = $self;
  genre  : String;
}

entity Authors : managed {
  key ID : Integer;
  name   : String(111);
}

type Rating : Integer enum { low = 1; high = 5; }

aspect Tracked {
  tracked : Boolean;
}

service CatalogService @(path: '/browse') {
  @readonly entity ListOfBooks as projection on Books { ID, title };
  action submitOrder(book : Books:ID, quantity : Integer) returns Integer;
}

extend Books with {
  isbn : String(13);
}
